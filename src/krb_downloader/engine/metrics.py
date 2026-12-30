# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Small rolling history buffer for the desktop speed graph."""
from __future__ import annotations

from collections import deque
from dataclasses import dataclass
from time import monotonic
from collections.abc import Callable


@dataclass(frozen=True)
class SpeedPoint:
    timestamp: float
    bytes_per_second: float


class SpeedHistory:
    def __init__(self, window_seconds: float = 60,
                 clock: Callable[[], float] = monotonic) -> None:
        if window_seconds <= 0:
            raise ValueError("window_seconds must be positive")
        self.window_seconds = window_seconds
        self.clock = clock
        self._points: deque[SpeedPoint] = deque()

    def add(self, bytes_per_second: float, at: float | None = None) -> None:
        if bytes_per_second < 0:
            raise ValueError("speed cannot be negative")
        now = self.clock() if at is None else at
        if self._points and now < self._points[-1].timestamp:
            raise ValueError("timestamps must be monotonic")
        self._points.append(SpeedPoint(now, float(bytes_per_second)))
        self._trim(now)

    def _trim(self, now: float) -> None:
        while self._points and now - self._points[0].timestamp > self.window_seconds:
            self._points.popleft()

    def snapshot(self) -> tuple[SpeedPoint, ...]:
        self._trim(self.clock())
        return tuple(self._points)

    def peak(self) -> float:
        points = self.snapshot()
        return max((point.bytes_per_second for point in points), default=0.0)
