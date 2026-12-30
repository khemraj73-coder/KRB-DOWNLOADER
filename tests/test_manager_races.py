# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
from krb_downloader.engine.manager import DownloadManager


def test_resume_during_dispatch_pause_window_is_safe(tmp_path):
    manager = DownloadManager()
    try:
        item_id = manager.add("https://files.example.test/file.bin", tmp_path)
        entry = manager.queue.claim()
        assert entry.id == item_id
        manager.queue.pause(item_id)
        manager.resume(item_id)
        assert entry.state == "downloading"
    finally:
        manager.close()


def test_resume_of_already_queued_item_does_not_duplicate_it():
    manager = DownloadManager()
    try:
        item_id = manager.add("https://files.example.test/file.bin", ".")
        manager.resume(item_id)
        assert [entry.id for entry in manager.snapshot()] == [item_id]
    finally:
        manager.close()
