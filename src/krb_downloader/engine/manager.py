# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Bounded asynchronous manager joining queue primitives to the HTTP engine."""
from __future__ import annotations

import threading
import time
import uuid
from concurrent.futures import Future, ThreadPoolExecutor
from pathlib import Path
from typing import Any, Callable

from .downloader import HttpDownloader
from .queue import DownloadQueue, Schedule, TokenBucket


class DownloadManager:
    def __init__(self, max_concurrent: int = 3, speed_limit_bps: int = 0,
                 event_callback: Callable[[dict[str, Any]], None] | None = None,
                 schedule: Schedule | None = None) -> None:
        self.queue = DownloadQueue(max_concurrent=max_concurrent)
        self.limiter = TokenBucket(speed_limit_bps, capacity=max(speed_limit_bps, 256 * 1024))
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
            priority: int = 0, category: str = "Other") -> str:
        item_id = uuid.uuid4().hex
        entry = self.queue.add(item_id, url, str(destination), priority, category)
        if filename:
            setattr(entry, "filename", filename)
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
                    downloader = HttpDownloader()
                    with self._lock:
                        self._active[entry.id] = downloader
                    future = self._executor.submit(self._run_one, entry, downloader)
                    with self._lock:
                        self._futures[entry.id] = future
                    continue
            self._wake.wait(0.25)
            self._wake.clear()

    def _run_one(self, entry: Any, downloader: HttpDownloader) -> None:
        def progress(event: dict[str, Any]) -> None:
            size = event.get("total")
            count = event.get("downloaded", 0)
            delay = self.limiter.consume(max(0, int(event.get("chunk_bytes", 0))))
            if delay:
                time.sleep(delay)
            self._emit(id=entry.id, **event)
        try:
            filename = getattr(entry, "filename", None)
            path = downloader.download(entry.url, entry.destination, filename=filename,
                                       progress_callback=progress)
            self.queue.finish(entry.id)
            self._emit(status="completed", id=entry.id, path=str(path))
        except Exception as exc:
            self.queue.finish(entry.id, error=str(exc))
            self._emit(status="failed", id=entry.id, error=str(exc))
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
        else:
            self.queue.pause(item_id)

    def resume(self, item_id: str) -> None:
        with self._lock:
            downloader = self._active.get(item_id)
        if downloader:
            downloader.resume()
        else:
            self.queue.requeue(item_id)
            self._wake.set()

    def cancel(self, item_id: str) -> None:
        with self._lock:
            downloader = self._active.get(item_id)
        if downloader:
            downloader.cancel()

    def snapshot(self):
        return self.queue.snapshot()

    def close(self, wait: bool = True) -> None:
        with self._lock:
            self._running = False
            self._closed = True
            for downloader in self._active.values():
                downloader.cancel()
        self._wake.set()
        if self._dispatcher and self._dispatcher is not threading.current_thread():
            self._dispatcher.join(timeout=2)
        self._executor.shutdown(wait=wait, cancel_futures=True)
