# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Thread-safe queue primitives, scheduling and cooperative bandwidth limiting."""
from __future__ import annotations

import heapq
import re
import threading
import time
from dataclasses import dataclass, field
from datetime import datetime
from collections.abc import Callable


@dataclass(order=True)
class QueueEntry:
    sort_key: tuple[int, int]
    id: str = field(compare=False)
    url: str = field(compare=False)
    destination: str = field(compare=False)
    category: str = field(default="Other", compare=False)
    filename: str | None = field(default=None, compare=False)
    state: str = field(default="queued", compare=False)
    downloaded: int = field(default=0, compare=False)
    total: int | None = field(default=None, compare=False)
    error: str | None = field(default=None, compare=False)


class DownloadQueue:
    """Priority queue with FIFO order inside each priority and bounded workers."""

    def __init__(self, max_concurrent: int = 3) -> None:
        if max_concurrent < 1:
            raise ValueError("max_concurrent must be at least one")
        self.max_concurrent = max_concurrent
        self._heap: list[QueueEntry] = []
        self._entries: dict[str, QueueEntry] = {}
        self._sequence = 0
        self._active: set[str] = set()
        self._lock = threading.RLock()

    def add(self, entry_id: str, url: str, destination: str,
            priority: int = 0, category: str = "Other",
            filename: str | None = None) -> QueueEntry:
        with self._lock:
            if entry_id in self._entries:
                raise ValueError(f"Duplicate queue id: {entry_id}")
            self._sequence += 1
            entry = QueueEntry((-priority, self._sequence), entry_id, url,
                               destination, category, filename)
            self._entries[entry_id] = entry
            heapq.heappush(self._heap, entry)
            return entry

    def claim(self) -> QueueEntry | None:
        with self._lock:
            if len(self._active) >= self.max_concurrent:
                return None
            while self._heap:
                entry = heapq.heappop(self._heap)
                if entry.state == "queued":
                    entry.state = "downloading"
                    self._active.add(entry.id)
                    return entry
            return None

    def finish(self, entry_id: str, error: str | None = None) -> None:
        with self._lock:
            entry = self._entries[entry_id]
            self._active.discard(entry_id)
            if entry.state == "cancelling":
                entry.state = "cancelled"
            elif entry.state == "pausing" and error:
                entry.state = "paused"
            else:
                entry.state = "failed" if error else "completed"
            entry.error = error

    def pause(self, entry_id: str) -> None:
        with self._lock:
            entry = self._entries[entry_id]
            if entry.state == "queued":
                entry.state = "paused"
                self._heap = [item for item in self._heap if item.id != entry_id]
                heapq.heapify(self._heap)
            elif entry.state == "downloading":
                entry.state = "pausing"

    def cancel(self, entry_id: str) -> None:
        with self._lock:
            entry = self._entries[entry_id]
            if entry.state in {"queued", "paused"}:
                entry.state = "cancelled"
                self._heap = [item for item in self._heap if item.id != entry_id]
                heapq.heapify(self._heap)
            elif entry.state in {"downloading", "pausing"}:
                entry.state = "cancelling"

    def requeue(self, entry_id: str) -> None:
        with self._lock:
            entry = self._entries[entry_id]
            if entry.state in {"queued", "downloading"}:
                return
            if entry.state == "pausing":
                entry.state = "downloading"
                return
            if entry.state not in {"paused", "failed"}:
                raise ValueError("Only paused or failed downloads can be requeued")
            self._sequence += 1
            entry.sort_key = (entry.sort_key[0], self._sequence)
            entry.state, entry.error = "queued", None
            heapq.heappush(self._heap, entry)

    def resume_active(self, entry_id: str) -> None:
        with self._lock:
            entry = self._entries[entry_id]
            if entry.state == "pausing":
                entry.state = "downloading"

    def record_progress(self, entry_id: str, downloaded: int,
                        total: int | None = None) -> None:
        with self._lock:
            entry = self._entries[entry_id]
            entry.downloaded = max(0, int(downloaded))
            entry.total = None if total is None else max(0, int(total))

    def snapshot(self) -> list[QueueEntry]:
        with self._lock:
            return list(self._entries.values())


class TokenBucket:
    """Thread-safe byte-per-second limiter; a rate of zero means unlimited."""

    def __init__(self, rate: float = 0, capacity: int | None = None,
                 clock: Callable[[], float] = time.monotonic) -> None:
        if rate < 0:
            raise ValueError("rate cannot be negative")
        if capacity is not None and capacity < 0:
            raise ValueError("capacity cannot be negative")
        self.rate = float(rate)
        self.capacity = float(capacity if capacity is not None else max(rate, 1))
        self.tokens = self.capacity
        self.clock = clock
        self._reserved_until = clock()
        self._lock = threading.Lock()

    def consume(self, amount: int) -> float:
        if amount < 0:
            raise ValueError("amount cannot be negative")
        if not self.rate or not amount:
            return 0.0
        with self._lock:
            now = self.clock()
            if now > self._reserved_until:
                self.tokens = min(
                    self.capacity, (now - self._reserved_until) * self.rate
                )
                self._reserved_until = now
            if self.tokens >= amount:
                self.tokens -= amount
                return 0.0
            deficit = amount - self.tokens
            self.tokens = 0.0
            start = max(now, self._reserved_until)
            delay = start - now + deficit / self.rate
            self._reserved_until = start + deficit / self.rate
            return delay


class Schedule:
    """Optional local-time start/stop gate with an injectable clock."""

    def __init__(self, start_at: datetime | None = None,
                 stop_at: datetime | None = None,
                 clock: Callable[[], datetime] = datetime.now) -> None:
        if start_at and stop_at and stop_at <= start_at:
            raise ValueError("stop_at must be later than start_at")
        self.start_at, self.stop_at, self.clock = start_at, stop_at, clock

    def may_start(self) -> bool:
        now = self.clock()
        return (self.start_at is None or now >= self.start_at) and (
            self.stop_at is None or now < self.stop_at)

    def should_stop(self) -> bool:
        return self.stop_at is not None and self.clock() >= self.stop_at

    @classmethod
    def from_local_iso(cls, start_at: str = "", stop_at: str = "") -> Schedule:
        """Build a schedule from local, timezone-naive ISO datetime strings."""
        pattern = r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}"
        if ((start_at and not re.fullmatch(pattern, start_at))
                or (stop_at and not re.fullmatch(pattern, stop_at))):
            raise ValueError("Schedule times must use YYYY-MM-DD HH:MM local format.")
        try:
            start = datetime.strptime(start_at, "%Y-%m-%d %H:%M") if start_at else None
            stop = datetime.strptime(stop_at, "%Y-%m-%d %H:%M") if stop_at else None
        except (TypeError, ValueError) as exc:
            raise ValueError("Schedule times must use YYYY-MM-DD HH:MM local format.") from exc
        if (start is not None and start.tzinfo is not None
                or stop is not None and stop.tzinfo is not None):
            raise ValueError("Schedule times must be local and timezone-naive.")
        return cls(start, stop)
