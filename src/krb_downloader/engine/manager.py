# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Bounded asynchronous manager joining queue primitives to the HTTP engine."""
from __future__ import annotations

import threading
import uuid
from concurrent.futures import Future, ThreadPoolExecutor
from pathlib import Path
from typing import Any
from collections.abc import Callable

from .downloader import HttpDownloader
from .queue import DownloadQueue, Schedule, TokenBucket


class DownloadManager:
    def __init__(self, max_concurrent: int = 3, speed_limit_bps: int = 0,
                 event_callback: Callable[[dict[str, Any]], None] | None = None,
                 schedule: Schedule | None = None) -> None:
        self.queue = DownloadQueue(max_concurrent=max_concurrent)
        self.chunk_size = (256 * 1024 if speed_limit_bps <= 0 else
                           min(256 * 1024, max(1, speed_limit_bps // 5)))
        self.limiter = TokenBucket(speed_limit_bps, capacity=self.chunk_size)
        self.callback = event_callback
        self.schedule = schedule or Schedule()
        self._executor = ThreadPoolExecutor(max_workers=max_concurrent,
                                             thread_name_prefix="krb-download")
        self._active: dict[str, HttpDownloader] = {}
        self._futures: dict[str, Future] = {}
        self._lock = threading.RLock()
        self._running = False
        self._closed = False
        self._wake = threading.Event()
        self._dispatcher: threading.Thread | None = None

    def _emit(self, **event: Any) -> None:
        if self.callback:
            self.callback(event)

    def add(self, url: str, destination: Path | str, filename: str | None = None,
            priority: int = 0, category: str = "Other",
            item_id: str | None = None) -> str:
        item_id = item_id or uuid.uuid4().hex
        self.queue.add(item_id, url, str(destination), priority, category, filename)
        self._emit(status="queued", id=item_id, url=url, category=category)
        self._wake.set()
        return item_id

    def start(self) -> None:
        with self._lock:
            if self._closed:
                raise RuntimeError("Download manager is closed")
            if self._running:
                return
            self._running = True
            self._dispatcher = threading.Thread(target=self._dispatch,
                                                name="krb-queue-dispatch", daemon=True)
            self._dispatcher.start()

    def _dispatch(self) -> None:
        while True:
            with self._lock:
                if not self._running:
                    return
            if self.schedule.may_start():
                entry = self.queue.claim()
                if entry is not None:
                    def progress(event: dict[str, Any], item_id: str = entry.id) -> None:
                        if event.get("status") == "downloading":
                            self.queue.record_progress(item_id, event.get("downloaded", 0),
                                                       event.get("total"))
                            self._emit(id=item_id, **event)
                    downloader = HttpDownloader(
                        chunk_size=self.chunk_size, rate_limiter=self.limiter.consume,
                        progress_callback=progress,
                    )
                    with self._lock:
                        if not self._running or self._closed:
                            self.queue.pause(entry.id)
                            self.queue.finish(entry.id, error="Download manager is closing.")
                            return
                        self._active[entry.id] = downloader
                        state = next(item for item in self.queue.snapshot()
                                     if item.id == entry.id).state
                        if state == "pausing":
                            downloader.pause()
                        elif state == "cancelling":
                            downloader.cancel()
                        try:
                            future = self._executor.submit(self._run_one, entry, downloader)
                        except RuntimeError:
                            self._active.pop(entry.id, None)
                            self.queue.pause(entry.id)
                            self.queue.finish(entry.id, error="Download manager is closing.")
                            return
                        self._futures[entry.id] = future
                    continue
            self._wake.wait(0.25)
            self._wake.clear()

    def _run_one(self, entry: Any, downloader: HttpDownloader) -> None:
        try:
            filename = getattr(entry, "filename", None)
            path = downloader.download(entry.url, entry.destination, filename=filename)
            self.queue.finish(entry.id)
            size = path.stat().st_size
            self.queue.record_progress(entry.id, size, size)
            self._emit(status="completed", id=entry.id, path=str(path),
                       downloaded=size, total=size)
        except Exception as exc:
            self.queue.finish(entry.id, error=str(exc))
            item = next(item for item in self.queue.snapshot() if item.id == entry.id)
            if item.state == "cancelled":
                downloader.cleanup_partial()
            self._emit(status=item.state, id=entry.id, error=str(exc),
                       downloaded=item.downloaded, total=item.total)
        finally:
            with self._lock:
                self._active.pop(entry.id, None)
                self._futures.pop(entry.id, None)
            self._wake.set()

    def pause(self, item_id: str) -> None:
        with self._lock:
            downloader = self._active.get(item_id)
        if downloader:
            downloader.pause()
        self.queue.pause(item_id)
        state = next(item for item in self.queue.snapshot() if item.id == item_id).state
        if state in {"paused", "pausing"}:
            self._emit(status="paused", id=item_id)

    def resume(self, item_id: str) -> None:
        with self._lock:
            downloader = self._active.get(item_id)
        if downloader:
            downloader.resume()
            self.queue.resume_active(item_id)
        else:
            self.queue.resume_active(item_id)
            self.queue.requeue(item_id)
            self._wake.set()
        state = next(item for item in self.queue.snapshot() if item.id == item_id).state
        if state in {"queued", "downloading"}:
            self._emit(status="resumed", id=item_id)

    def cancel(self, item_id: str) -> None:
        with self._lock:
            downloader = self._active.get(item_id)
        if downloader:
            self.queue.cancel(item_id)
            downloader.cancel()
        else:
            self.queue.cancel(item_id)
            state = next(item for item in self.queue.snapshot() if item.id == item_id).state
            if state == "cancelled":
                self._emit(status="cancelled", id=item_id)

    def snapshot(self):
        return self.queue.snapshot()

    def close(self, wait: bool = True) -> None:
        with self._lock:
            self._running = False
            self._closed = True
            for item_id, downloader in self._active.items():
                self.queue.pause(item_id)
                downloader.cancel()
        self._wake.set()
        if self._dispatcher and self._dispatcher is not threading.current_thread():
            self._dispatcher.join(timeout=2)
        self._executor.shutdown(wait=wait, cancel_futures=True)
