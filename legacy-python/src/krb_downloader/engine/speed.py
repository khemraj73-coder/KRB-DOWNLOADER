# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Clock-injectable sliding-window and EMA speed meter."""
from collections import deque
from dataclasses import dataclass
from time import monotonic
from collections.abc import Callable

@dataclass(frozen=True)
class SpeedSnapshot:
    current_bps: float
    average_bps: float
    ema_bps: float
    eta_seconds: float | None

class SpeedMeter:
    def __init__(self, window: float = 3.0, ema_alpha: float = 0.35,
                 clock: Callable[[], float] = monotonic) -> None:
        if window <= 0 or not 0 < ema_alpha <= 1:
            raise ValueError("window must be positive and ema_alpha in (0, 1]")
        self.window, self.alpha, self.clock = window, ema_alpha, clock
        self.samples: deque[tuple[float, int]] = deque()
        self.total_bytes = 0
        self.started = clock()
        self.ema = 0.0
        self._last_time = self.started

    def add(self, byte_count: int, at: float | None = None) -> None:
        if byte_count < 0:
            raise ValueError("byte_count cannot be negative")
        now = self.clock() if at is None else at
        if now < self._last_time:
            raise ValueError("clock must be monotonic")
        elapsed = now - self._last_time
        self._last_time = now
        instant = byte_count / elapsed if elapsed > 0 else 0.0
        self.ema = instant if self.ema == 0 else self.alpha * instant + (1 - self.alpha) * self.ema
        self.samples.append((now, byte_count))
        self.total_bytes += byte_count
        self._trim(now)

    def _trim(self, now: float) -> None:
        while self.samples and now - self.samples[0][0] > self.window:
            self.samples.popleft()

    def snapshot(self, remaining_bytes: int | None = None) -> SpeedSnapshot:
        now = self.clock()
        self._trim(now)
        if len(self.samples) >= 2:
            series = list(self.samples)
            duration = series[-1][0] - series[0][0]
            current = sum(item[1] for item in series[1:]) / duration if duration > 0 else 0.0
        else:
            current = 0.0
        elapsed = max(now - self.started, 1e-9)
        average = self.total_bytes / elapsed
        eta = (remaining_bytes / current if remaining_bytes is not None
               and remaining_bytes >= 0 and current > 0 else None)
        return SpeedSnapshot(current, average, self.ema, eta)
