# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Local SQLite download history and atomic JSON settings."""
from __future__ import annotations

import json
import os
import sqlite3
from contextlib import contextmanager
from collections.abc import Iterator
import tempfile
from datetime import datetime
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit


DEFAULT_SETTINGS: dict[str, Any] = {
    "language": "ne",
    "theme": "dark",
    "max_concurrent": 3,
    "segments": 8,
    "speed_limit_bps": 0,
    "download_directory": "",
    "update_checks": True,
    "update_skip_version": "",
    "clipboard_monitor": False,
    "reduce_motion": False,
    "first_run": True,
    "schedule_start_at": "",
    "schedule_stop_at": "",
}


class HistoryStore:
    """SQLite history. Authentication secrets are intentionally not accepted."""

    def __init__(self, path: Path | str) -> None:
        self.path = Path(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self._initialise()

    @contextmanager
    def _connect(self) -> Iterator[sqlite3.Connection]:
        connection = sqlite3.connect(self.path, timeout=10)
        connection.execute("PRAGMA secure_delete=ON")
        connection.row_factory = sqlite3.Row
        try:
            yield connection
            connection.commit()
        except BaseException:
            connection.rollback()
            raise
        finally:
            connection.close()

    def _initialise(self) -> None:
        with self._connect() as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.execute("""
                CREATE TABLE IF NOT EXISTS downloads (
                    id TEXT PRIMARY KEY,
                    url TEXT NOT NULL,
                    filename TEXT NOT NULL,
                    category TEXT NOT NULL DEFAULT 'Other',
                    state TEXT NOT NULL,
                    total_bytes INTEGER,
                    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                    completed_at TEXT,
                    error TEXT
                )
            """)
            existing = {row["name"] for row in db.execute("PRAGMA table_info(downloads)")}
            migrations = {
                "category": "TEXT NOT NULL DEFAULT 'Other'",
                "total_bytes": "INTEGER",
                "downloaded_bytes": "INTEGER NOT NULL DEFAULT 0",
                "created_at": "TEXT",
                "completed_at": "TEXT",
                "error": "TEXT",
            }
            for column, definition in migrations.items():
                if column not in existing:
                    db.execute(f"ALTER TABLE downloads ADD COLUMN {column} {definition}")
            db.execute("UPDATE downloads SET created_at=CURRENT_TIMESTAMP WHERE created_at IS NULL")
            db.execute("CREATE INDEX IF NOT EXISTS idx_downloads_created ON downloads(created_at)")
            db.execute("PRAGMA user_version = 2")

    def add(self, item: dict[str, Any]) -> None:
        forbidden = {"password", "token", "authorization", "cookie", "secret"}
        if forbidden.intersection(key.lower() for key in item):
            raise ValueError("Credentials must never be stored in download history")
        url = item["url"]
        if (not isinstance(url, str) or len(url) > 8192
                or any(ord(char) < 32 or ord(char) == 127 for char in url)):
            raise ValueError("Invalid URL is not stored in history")
        try:
            parsed = urlsplit(url)
            _ = parsed.port
        except ValueError as exc:
            raise ValueError("Invalid URL is not stored in download history") from exc
        if (parsed.scheme.lower() not in {"http", "https"} or not parsed.hostname
                or parsed.username is not None or parsed.password is not None
                or parsed.query or parsed.fragment or "?" in url or "#" in url):
            raise ValueError("Credential-bearing or query-signed URLs are not stored in download history")
        with self._connect() as db:
            db.execute("""
                INSERT INTO downloads
                (id,url,filename,category,state,total_bytes,downloaded_bytes,error)
                VALUES (:id,:url,:filename,:category,:state,:total_bytes,:downloaded_bytes,:error)
            """, {
                "id": item["id"], "url": item["url"], "filename": item["filename"],
                "category": item.get("category", "Other"), "state": item.get("state", "queued"),
                "total_bytes": item.get("total_bytes"),
                "downloaded_bytes": item.get("downloaded_bytes", 0), "error": item.get("error"),
            })

    def update(self, item_id: str, state: str, downloaded_bytes: int,
               total_bytes: int | None = None, error: str | None = None) -> None:
        with self._connect() as db:
            db.execute("""
                UPDATE downloads SET state=?, downloaded_bytes=?, total_bytes=?, error=?,
                completed_at=CASE WHEN ?='completed' THEN CURRENT_TIMESTAMP ELSE completed_at END
                WHERE id=?
            """, (state, downloaded_bytes, total_bytes, error, state, item_id))

    def list(self, limit: int = 500) -> list[dict[str, Any]]:
        if not 1 <= limit <= 10000:
            raise ValueError("limit must be between 1 and 10000")
        with self._connect() as db:
            purged = False
            for row in list(db.execute("SELECT id,url FROM downloads")):
                try:
                    parsed = urlsplit(row["url"])
                    _ = parsed.port
                    sensitive = bool(
                        parsed.scheme.lower() not in {"http", "https"} or not parsed.hostname
                        or parsed.username is not None or parsed.password is not None
                        or parsed.query or parsed.fragment or "?" in row["url"]
                        or "#" in row["url"]
                    )
                except ValueError:
                    sensitive = True
                if sensitive:
                    db.execute("DELETE FROM downloads WHERE id=?", (row["id"],))
                    purged = True
            if purged:
                db.commit()
                db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
            return [dict(row) for row in db.execute(
                "SELECT * FROM downloads ORDER BY created_at DESC LIMIT ?", (limit,)
            )]


def parse_local_datetime(value: str) -> datetime | None:
    if not value:
        return None
    try:
        parsed = datetime.fromisoformat(value)
    except ValueError as exc:
        raise ValueError("Schedule values must be ISO local date-times.") from exc
    if parsed.tzinfo is not None:
        raise ValueError("Schedule values must use local time without a timezone suffix.")
    return parsed


def load_settings(path: Path | str) -> dict[str, Any]:
    target = Path(path)
    if not target.exists():
        return dict(DEFAULT_SETTINGS)
    try:
        with target.open(encoding="utf-8") as stream:
            loaded = json.load(stream)
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return dict(DEFAULT_SETTINGS)
    if not isinstance(loaded, dict):
        return dict(DEFAULT_SETTINGS)
    settings = {**DEFAULT_SETTINGS, **loaded}
    if settings.get("language") not in {"ne", "en", "hi"}:
        settings["language"] = "ne"
    if settings.get("theme") not in {"dark", "light"}:
        settings["theme"] = "dark"
    for key, default, minimum, maximum in (
        ("max_concurrent", 3, 1, 16),
        ("segments", 8, 1, 32),
        ("speed_limit_bps", 0, 0, 1_000_000_000),
    ):
        try:
            settings[key] = min(max(int(settings[key]), minimum), maximum)
        except (TypeError, ValueError):
            settings[key] = default
    if not isinstance(settings.get("reduce_motion"), bool):
        settings["reduce_motion"] = False
    if not isinstance(settings.get("download_directory"), str):
        settings["download_directory"] = ""
    for key in ("schedule_start_at", "schedule_stop_at"):
        if not isinstance(settings.get(key), str):
            settings[key] = ""
        try:
            parse_local_datetime(settings[key])
        except ValueError:
            settings[key] = ""
    try:
        start_at = parse_local_datetime(settings["schedule_start_at"])
        stop_at = parse_local_datetime(settings["schedule_stop_at"])
        if start_at and stop_at and stop_at <= start_at:
            settings["schedule_start_at"] = ""
            settings["schedule_stop_at"] = ""
    except ValueError:
        settings["schedule_start_at"] = ""
        settings["schedule_stop_at"] = ""
    if not isinstance(settings.get("update_skip_version"), str):
        settings["update_skip_version"] = ""
    for key in ("update_checks", "clipboard_monitor", "first_run"):
        if not isinstance(settings.get(key), bool):
            settings[key] = DEFAULT_SETTINGS[key]
    return settings


def save_settings(path: Path | str, settings: dict[str, Any]) -> None:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=f".{target.name}.", dir=target.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as stream:
            json.dump({**DEFAULT_SETTINGS, **settings}, stream, ensure_ascii=False, indent=2)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, target)
    except BaseException:
        try:
            os.unlink(temporary)
        except FileNotFoundError:
            pass
        raise


def resolve_data_directory(portable_marker: Path | str, app_name: str = "KRB DOWNLOADER",
                           local_app_data: Path | str | None = None,
                           home: Path | str | None = None) -> Path:
    marker = Path(portable_marker)
    if marker.exists():
        return marker.parent / "data"
    if local_app_data is not None:
        root = Path(local_app_data)
    else:
        user_home = Path(home) if home is not None else Path.home()
        root = Path(os.environ.get("LOCALAPPDATA") or user_home / ".local" / "share")
    return root / app_name

