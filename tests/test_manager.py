# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
import threading

from conftest import PAYLOAD
from krb_downloader.engine.manager import DownloadManager


def test_manager_runs_and_records_completion(server, tmp_path):
    done = threading.Event()
    events = []

    def on_event(event):
        events.append(event)
        if event.get("status") in {"completed", "failed"}:
            done.set()

    manager = DownloadManager(max_concurrent=2, event_callback=on_event)
    try:
        item_id = manager.add(server + "/file", tmp_path)
        manager.start()
        assert done.wait(10)
        item = next(item for item in manager.snapshot() if item.id == item_id)
        assert item.state == "completed", events
        assert (tmp_path / "fixture.bin").read_bytes() == PAYLOAD
        assert any(event.get("status") == "completed" for event in events)
    finally:
        manager.close()

def test_manager_can_cancel_queued_item(tmp_path):
    manager = DownloadManager()
    try:
        item_id = manager.add("https://example.test/a", tmp_path)
        manager.cancel(item_id)
        item = next(item for item in manager.snapshot() if item.id == item_id)
        assert item.state == "cancelled"
    finally:
        manager.close()

def test_manager_restores_stable_history_id(tmp_path):
    manager = DownloadManager()
    try:
        item_id = manager.add("https://example.test/a", tmp_path, item_id="history-123")
        assert item_id == "history-123"
        assert manager.snapshot()[0].id == "history-123"
    finally:
        manager.close()
