# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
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

def test_manager_cleans_partial_files_after_explicit_active_cancel(monkeypatch, tmp_path):
    from krb_downloader.engine import manager as manager_module
    from krb_downloader.engine.downloader import DownloadError

    started = threading.Event()
    cancelled = threading.Event()
    part = tmp_path / "active.bin.part"
    state = tmp_path / "active.bin.state.json"

    class FakeDownloader:
        def __init__(self, **kwargs):
            self.stop = threading.Event()

        def download(self, *_args, **_kwargs):
            part.write_bytes(b"partial")
            state.write_text("{}", encoding="utf-8")
            started.set()
            while not self.stop.wait(0.01):
                pass
            raise DownloadError("Download cancelled.")

        def cancel(self):
            self.stop.set()

        def cleanup_partial(self):
            part.unlink(missing_ok=True)
            state.unlink(missing_ok=True)

    monkeypatch.setattr(manager_module, "HttpDownloader", FakeDownloader)
    manager = DownloadManager(event_callback=lambda event: (
        cancelled.set() if event.get("status") == "cancelled" else None
    ))
    try:
        item_id = manager.add("https://example.test/active.bin", tmp_path)
        manager.start()
        assert started.wait(5)
        manager.cancel(item_id)
        assert cancelled.wait(5)
        assert not part.exists()
        assert not state.exists()
    finally:
        manager.close()
