# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import pytest

from krb_downloader.engine.metrics import SpeedHistory


def test_speed_history_keeps_last_window():
    now = [0.0]
    history = SpeedHistory(window_seconds=60, clock=lambda: now[0])
    history.add(100)
    now[0] = 30
    history.add(200)
    now[0] = 61
    history.add(300)
    assert [point.bytes_per_second for point in history.snapshot()] == [200, 300]
    assert history.peak() == 300


def test_speed_history_rejects_negative_speed():
    history = SpeedHistory()
    with pytest.raises(ValueError):
        history.add(-1)
