# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
from datetime import datetime, timedelta

import pytest

from krb_downloader.engine.categories import categorise
from krb_downloader.engine.queue import DownloadQueue, Schedule, TokenBucket
from krb_downloader.engine.storage import HistoryStore, load_settings, save_settings


def test_priority_queue_and_concurrency():
    queue = DownloadQueue(max_concurrent=1)
    queue.add("low", "https://example.test/low", ".", priority=0)
    queue.add("high", "https://example.test/high", ".", priority=10)
    first = queue.claim()
    assert first.id == "high"
    assert queue.claim() is None
    queue.finish(first.id)
    assert queue.claim().id == "low"


def test_paused_queue_item_can_be_requeued():
    queue = DownloadQueue()
    queue.add("one", "https://example.test/a", ".")
    queue.pause("one")
    queue.requeue("one")
    assert queue.claim().id == "one"


def test_token_bucket_uses_injected_clock():
    now = [10.0]
    bucket = TokenBucket(rate=10, capacity=10, clock=lambda: now[0])
    assert bucket.consume(10) == 0
    assert bucket.consume(5) == pytest.approx(0.5)
    now[0] += 0.5
    assert bucket.consume(5) == pytest.approx(0.5)


def test_schedule_uses_injected_clock():
    now = [datetime(2026, 1, 1, 10)]
    schedule = Schedule(now[0] + timedelta(hours=1), now[0] + timedelta(hours=2),
                        clock=lambda: now[0])
    assert not schedule.may_start()
    now[0] += timedelta(hours=1)
    assert schedule.may_start()
    now[0] += timedelta(hours=1)
    assert schedule.should_stop()


def test_categories_and_custom_rules():
    assert categorise("photo.PNG") == "Images"
    assert categorise("custom.foo", {"Custom": [".foo"]}) == "Custom"
    assert categorise("unknown.bin") == "Other"


def test_history_persistence_and_no_secrets(tmp_path):
    store = HistoryStore(tmp_path / "history.db")
    store.add({"id": "1", "url": "https://example.test/a", "filename": "a.bin",
               "state": "queued"})
    assert store.list()[0]["id"] == "1"
    with pytest.raises(ValueError):
        store.add({"id": "2", "url": "x", "filename": "x", "password": "never"})


def test_settings_atomic_roundtrip(tmp_path):
    path = tmp_path / "settings.json"
    assert load_settings(path)["language"] == "ne"
    assert load_settings(path)["first_run"] is True
    save_settings(path, {"language": "en", "segments": 4})
    assert load_settings(path)["segments"] == 4


def test_paused_queue_entry_is_not_duplicated_on_resume():
    queue = DownloadQueue()
    queue.add("one", "https://example.test/a", ".")
    queue.pause("one")
    assert queue.claim() is None
    queue.requeue("one")
    assert queue.claim().id == "one"
    assert queue.claim() is None


def test_cancelled_queue_entry_is_not_claimed():
    queue = DownloadQueue()
    queue.add("one", "https://example.test/a", ".")
    queue.cancel("one")
    assert queue.claim() is None


def test_active_cancel_finishes_as_cancelled():
    queue = DownloadQueue()
    queue.add("one", "https://example.test/a", ".")
    item = queue.claim()
    queue.cancel(item.id)
    queue.finish(item.id, error="Download cancelled.")
    assert queue.snapshot()[0].state == "cancelled"


def test_token_bucket_reserves_sequential_slots_for_concurrent_workers():
    now = [0.0]
    bucket = TokenBucket(rate=10, capacity=0, clock=lambda: now[0])
    assert bucket.consume(5) == pytest.approx(0.5)
    assert bucket.consume(5) == pytest.approx(1.0)
    now[0] += 0.5
    assert bucket.consume(5) == pytest.approx(1.0)

def test_active_cancellation_is_terminal_cancelled():
    queue = DownloadQueue()
    queue.add("active", "https://example.test/file", ".")
    entry = queue.claim()
    queue.cancel(entry.id)
    queue.finish(entry.id, error="cancelled")
    assert entry.state == "cancelled"

def test_history_rejects_signed_urls(tmp_path):
    store = HistoryStore(tmp_path / "history.db")
    with pytest.raises(ValueError, match="query-signed"):
        store.add({
            "id": "signed",
            "url": "https://example.test/file?token=secret",
            "filename": "file",
        })
    assert store.list() == []

def test_history_list_purges_legacy_signed_urls(tmp_path):
    import sqlite3

    path = tmp_path / "history.db"
    store = HistoryStore(path)
    with sqlite3.connect(path) as db:
        db.execute(
            "INSERT INTO downloads (id,url,filename,state) VALUES (?,?,?,?)",
            ("legacy", "https://example.test/file?token=old", "file", "queued"),
        )
    assert store.list() == []
    with sqlite3.connect(path) as db:
        assert db.execute("SELECT COUNT(*) FROM downloads").fetchone()[0] == 0

def test_settings_are_sanitised_and_corrupt_file_recovers(tmp_path):
    path = tmp_path / "settings.json"
    path.write_text(
        '{"max_concurrent": 999, "segments": "broken", "theme": "system", '
        '"speed_limit_bps": -5, "clipboard_monitor": "yes"}',
        encoding="utf-8",
    )
    settings = load_settings(path)
    assert settings["max_concurrent"] == 16
    assert settings["segments"] == 8
    assert settings["theme"] == "dark"
    assert settings["speed_limit_bps"] == 0
    assert settings["clipboard_monitor"] is False
    path.write_text("{broken", encoding="utf-8")
    assert load_settings(path)["language"] == "ne"

def test_portable_mode_uses_data_next_to_marker(tmp_path):
    from krb_downloader.engine.storage import resolve_data_directory

    marker = tmp_path / "portable.flag"
    marker.touch()
    assert resolve_data_directory(marker) == tmp_path / "data"


def test_normal_mode_uses_user_data_directory(tmp_path):
    from krb_downloader.engine.storage import resolve_data_directory

    marker = tmp_path / "portable.flag"
    assert resolve_data_directory(marker, local_app_data=tmp_path / "profile") == (
        tmp_path / "profile" / "KRB DOWNLOADER"
    )


def test_active_paused_entry_can_be_cancelled():
    queue = DownloadQueue()
    queue.add("active", "https://example.test/file", ".")
    entry = queue.claim()
    queue.pause(entry.id)
    queue.cancel(entry.id)
    queue.finish(entry.id, error="cancelled")
    assert entry.state == "cancelled"

def test_history_schema_migrates_older_database(tmp_path):
    import sqlite3

    path = tmp_path / "legacy.db"
    with sqlite3.connect(path) as db:
        db.execute(
            "CREATE TABLE downloads (id TEXT PRIMARY KEY, url TEXT NOT NULL, "
            "filename TEXT NOT NULL, state TEXT NOT NULL)"
        )
        db.execute(
            "INSERT INTO downloads (id,url,filename,state) VALUES (?,?,?,?)",
            ("old", "https://example.test/file.bin", "file.bin", "completed"),
        )
    store = HistoryStore(path)
    rows = store.list()
    assert rows[0]["id"] == "old"
    assert rows[0]["category"] == "Other"
    assert rows[0]["downloaded_bytes"] == 0
    with sqlite3.connect(path) as db:
        assert db.execute("PRAGMA user_version").fetchone()[0] == 2


def test_token_bucket_rejects_negative_capacity():
    with pytest.raises(ValueError, match="capacity"):
        TokenBucket(rate=10, capacity=-1)

def test_schedule_parses_local_iso_datetimes():
    schedule = Schedule.from_local_iso("2026-12-12 21:00", "2026-12-12 23:00")
    assert schedule.start_at == datetime(2026, 12, 12, 21, 0)
    assert schedule.stop_at == datetime(2026, 12, 12, 23, 0)


@pytest.mark.parametrize(("start", "stop"), [
    ("not a date", ""),
    ("2026-12-12T21:00+03:00", ""),
    ("2026-12-12T21:00", ""),
    ("2026-12-12", ""),
    ("2026-12-12 23:00", "2026-12-12 22:00"),
])
def test_schedule_rejects_invalid_local_iso_settings(start, stop):
    with pytest.raises(ValueError):
        Schedule.from_local_iso(start, stop)


def test_graceful_shutdown_preserves_active_item_as_paused():
    queue = DownloadQueue()
    queue.add("active", "https://example.test/file", ".")
    entry = queue.claim()
    queue.pause(entry.id)
    queue.finish(entry.id, error="manager closing")
    assert entry.state == "paused"

@pytest.mark.parametrize("url", [
    "https://@example.test/file.bin",
    "https://example.test:invalid/file.bin",
    "https:///file.bin",
    "https://example.test/file.bin?",
    "https://example.test/file.bin#",
    "ftp://example.test/file.bin",
])
def test_history_rejects_malformed_or_non_http_urls(tmp_path, url):
    store = HistoryStore(tmp_path / "history.db")
    with pytest.raises(ValueError):
        store.add({"id": "bad", "url": url, "filename": "file.bin"})
