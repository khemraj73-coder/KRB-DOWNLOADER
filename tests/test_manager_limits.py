# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
from krb_downloader.engine.manager import DownloadManager


def test_low_bandwidth_limit_uses_small_chunks_and_burst():
    manager = DownloadManager(speed_limit_bps=1024)
    try:
        assert manager.chunk_size == 204
        assert manager.limiter.capacity == 204
    finally:
        manager.close()


def test_unlimited_manager_uses_standard_chunk_size():
    manager = DownloadManager(speed_limit_bps=0)
    try:
        assert manager.chunk_size == 256 * 1024
        assert manager.limiter.consume(256 * 1024) == 0
    finally:
        manager.close()
