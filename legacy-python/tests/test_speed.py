# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
from krb_downloader.engine.speed import SpeedMeter

def test_speed_meter_simulated_clock():
    now = [0.0]
    meter = SpeedMeter(window=3, clock=lambda: now[0])
    now[0] = 1.0
    meter.add(1000)
    now[0] = 2.0
    meter.add(1000)
    result = meter.snapshot(2000)
    assert result.current_bps == 1000
    assert result.average_bps == 1000
    assert result.eta_seconds == 2
    now[0] = 6.0
    assert meter.snapshot(10).current_bps == 0

def test_unknown_total_has_no_eta():
    meter = SpeedMeter(clock=lambda: 1.0)
    assert meter.snapshot(None).eta_seconds is None
