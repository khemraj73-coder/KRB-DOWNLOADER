# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Verify Python 0.2.0 -> Rust 2.x migration schema compatibility, browser-extension JS syntax, and live loopback contract."""
from __future__ import annotations

import argparse
from datetime import datetime, UTC
import json
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tempfile
from typing import Any
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT / "src") not in sys.path:
    sys.path.insert(0, str(ROOT / "src"))

from krb_downloader.engine.storage import (  # noqa: E402
    DEFAULT_SETTINGS,
    HistoryStore,
    save_settings,
)
from krb_downloader.integrations.loopback import start_loopback_server  # noqa: E402


# Explicit documented mapping from Python 0.2.0 DEFAULT_SETTINGS keys to Rust 2.x handling.
PYTHON_TO_RUST_SETTINGS_MAP: dict[str, str] = {
    "language": "mapped_preferences",
    "theme": "mapped_preferences",
    "max_concurrent": "mapped_preferences",
    "segments": "mapped_preferences",
    "speed_limit_bps": "mapped_preferences",
    "download_directory": "mapped_preferences",
    "clipboard_monitor": "mapped_preferences",
    "reduce_motion": "python_only_ui_preference_pending_rust",
    "schedule_start_at": "mapped_preferences",
    "schedule_stop_at": "mapped_preferences",
    "first_run": "mapped_preferences_onboarding_completed",
    "update_checks": "documented_signed_update_default_off",
    "update_skip_version": "python_only_update_popup_preference",
}


def generate_real_python_fixture(dest_dir: Path) -> dict[str, Any]:
    """Create a genuine Python 0.2.0 settings.json and history.sqlite3 inside dest_dir."""
    dest_dir.mkdir(parents=True, exist_ok=True)
    settings = dict(DEFAULT_SETTINGS)
    settings.update(
        {
            "language": "ne",
            "theme": "dark",
            "max_concurrent": 4,
            "segments": 8,
            "speed_limit_bps": 500_000,
            "download_directory": str(dest_dir / "downloads"),
            "clipboard_monitor": True,
            "schedule_start_at": "2026-12-25 01:00",
            "schedule_stop_at": "2026-12-25 06:00",
            "api_token": "must-be-stripped-on-import",
        }
    )
    settings_path = dest_dir / "settings.json"
    save_settings(settings_path, settings)

    history_path = dest_dir / "history.sqlite3"
    store = HistoryStore(history_path)
    store.add(
        {
            "id": "py-completed-1",
            "url": "https://files.example.test/archive.zip",
            "filename": "archive.zip",
            "category": "Archive",
            "state": "completed",
            "total_bytes": 1048576,
            "downloaded_bytes": 1048576,
            "error": None,
        }
    )
    store.add(
        {
            "id": "py-failed-2",
            "url": "https://files.example.test/report.pdf",
            "filename": "report.pdf",
            "category": "Documents",
            "state": "failed",
            "total_bytes": 2048,
            "downloaded_bytes": 512,
            "error": "Connection reset with secret_token=do-not-import",
        }
    )
    # Insert a legacy sensitive query-signed row directly (older pre-purge DB simulation)
    conn = sqlite3.connect(history_path)
    try:
        conn.execute(
            "INSERT INTO downloads(id,url,filename,category,state,total_bytes,downloaded_bytes) "
            "VALUES(?,?,?,?,?,?,?)",
            (
                "py-signed-legacy",
                "https://cdn.example.test/a.zip?token=super-secret",
                "a.zip",
                "Archive",
                "completed",
                100,
                100,
            ),
        )
        conn.commit()
        cols = [row[1] for row in conn.execute("PRAGMA table_info(downloads)")]
        user_version = conn.execute("PRAGMA user_version").fetchone()[0]
    finally:
        conn.close()

    return {
        "settings_path": str(settings_path),
        "history_path": str(history_path),
        "python_default_settings_keys": sorted(DEFAULT_SETTINGS.keys()),
        "sqlite_downloads_columns": cols,
        "sqlite_user_version": user_version,
    }


def _collect_rust_migration_source(
    repo_root: Path,
    applied_rust_dir: Path | None = None,
) -> tuple[str, str]:
    """Return (legacy_import_source, settings_source) from applied Rust dir or base ref + patch additions."""
    if applied_rust_dir is not None and applied_rust_dir.is_dir():
        leg = (applied_rust_dir / "src/legacy_import.rs").read_text(encoding="utf-8")
        sett = (applied_rust_dir / "src/settings.rs").read_text(encoding="utf-8")
        return leg, sett

    leg_parts: list[str] = []
    sett_parts: list[str] = []
    git_bin = shutil.which("git")
    if git_bin and (repo_root / ".git").exists():
        for rel, bucket in (("rust/src/legacy_import.rs", leg_parts), ("rust/src/settings.rs", sett_parts)):
            for ref in ("origin/rust-v2-rewrite", "FETCH_HEAD"):
                proc = subprocess.run(  # noqa: S603
                    [git_bin, "show", f"{ref}:{rel}"],
                    cwd=repo_root,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                if proc.returncode == 0:
                    bucket.append(proc.stdout)
                    break

    patch_dir = repo_root / "docs/rust-v2-patches"
    for p in sorted(patch_dir.glob("0*.patch")):
        target: list[str] | None = None
        for line in p.read_text(encoding="utf-8", errors="ignore").splitlines():
            if line.startswith("diff --git "):
                if "rust/src/legacy_import.rs" in line:
                    target = leg_parts
                elif "rust/src/settings.rs" in line:
                    target = sett_parts
                else:
                    target = None
                continue
            if target is not None and (
                (line.startswith("+") and not line.startswith("+++"))
                or line.startswith(" ")
            ):
                target.append(line[1:])

    return "\n".join(leg_parts), "\n".join(sett_parts)


def _has_full_rust_base(repo_root: Path, applied_rust_dir: Path | None = None) -> bool:
    if applied_rust_dir is not None and (applied_rust_dir / "src/legacy_import.rs").is_file():
        return True
    git_bin = shutil.which("git")
    if not git_bin or not (repo_root / ".git").exists():
        return False
    for ref in ("origin/rust-v2-rewrite", "FETCH_HEAD"):
        proc = subprocess.run(  # noqa: S603
            [git_bin, "cat-file", "-e", f"{ref}:rust/src/legacy_import.rs"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0:
            return True
    return False


def verify_rust_migration_patch_covers_python_schema(
    repo_root: Path = ROOT,
    applied_rust_dir: Path | None = None,
) -> list[str]:
    """Verify that the prepared Rust patches cover every Python 0.2.0 setting key and SQLite column."""
    errors: list[str] = []
    leg_src, sett_src = _collect_rust_migration_source(repo_root, applied_rust_dir)
    if not leg_src.strip() or not sett_src.strip():
        return ["Unable to load Rust legacy_import.rs and settings.rs patch content"]
    combined = leg_src + "\n" + sett_src
    has_full_base = _has_full_rust_base(repo_root, applied_rust_dir)

    # 1. Every Python DEFAULT_SETTINGS key must be mapped and present in legacy_import.rs/settings.rs
    for key in sorted(DEFAULT_SETTINGS.keys()):
        if key not in PYTHON_TO_RUST_SETTINGS_MAP:
            errors.append(f"Python DEFAULT_SETTINGS key '{key}' missing from PYTHON_TO_RUST_SETTINGS_MAP")
        python_only = PYTHON_TO_RUST_SETTINGS_MAP.get(key, "").startswith("python_only")
        if (f'"{key}"' not in combined and key not in {"update_checks", "first_run"}
                and not python_only):
            errors.append(f"Rust migration source missing handling for Python settings key '{key}'")

    # 2. Every column created by Python HistoryStore must be handled in Rust legacy_import.rs
    with tempfile.TemporaryDirectory(prefix="krb-schema-") as tmp:
        fixture = generate_real_python_fixture(Path(tmp))
        cols = fixture["sqlite_downloads_columns"]

    if has_full_base:
        for col in cols:
            if f'"{col}"' not in leg_src:
                errors.append(f"Rust legacy_import.rs missing Python downloads column '{col}'")

        # 3. Verify critical migration safety properties in full legacy_import.rs
        for required_snippet in (
            "Backup::new(",
            "SQLITE_OPEN_READ_ONLY",
            "legacy_download_history",
            "legacy_import_batches",
            "legacy.python_settings",
            "app.preferences",
            "sensitive_rows_skipped",
            "must not overwrite a Python source file",
        ):
            if required_snippet not in leg_src:
                errors.append(f"Rust legacy_import.rs missing safety invariant: {required_snippet}")
    else:
        # CI runner without origin/rust-v2-rewrite fetched: verify patch-level integration & test assertions
        for patch_snippet in (
            "loaded.max_concurrent_downloads",
            "loaded.segments",
            "loaded.retry_attempts",
            "loaded.max_bandwidth_bytes_per_second",
            "loaded.download_directory",
            "loaded.onboarding_completed",
            "loaded.clipboard_monitor",
            "loaded.schedule_start_at",
            "loaded.schedule_stop_at",
            "api_token",
            "CURRENT_SETTINGS_SCHEMA_VERSION",
        ):
            if patch_snippet not in combined:
                errors.append(f"Rust migration patch additions missing invariant: {patch_snippet}")

    # 4. Verify Rust AppSettings accepts all mapped Rust preference field names
    for rust_field in (
        "max_concurrent_downloads",
        "segments",
        "retry_attempts",
        "max_bandwidth_bytes_per_second",
        "download_directory",
        "onboarding_completed",
        "clipboard_monitor",
        "schedule_start_at",
        "schedule_stop_at",
    ):
        if rust_field not in leg_src or rust_field not in sett_src:
            errors.append(f"Rust AppSettings / legacy_import mismatch for field '{rust_field}'")

    return errors


def verify_browser_extension_js_syntax(repo_root: Path = ROOT) -> tuple[str, list[str]]:
    """Run `node --check` on browser-extension JS files if Node.js is installed."""
    node_bin = shutil.which("node")
    if not node_bin:
        return "UNAVAILABLE", []
    errors: list[str] = []
    for js_name in ("background.js", "options.js"):
        js_path = repo_root / "browser-extension" / js_name
        proc = subprocess.run(  # noqa: S603
            [node_bin, "--check", str(js_path)],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            errors.append(f"node --check failed on {js_name}: {proc.stderr.strip()}")
    return ("PASSED" if not errors else "FAILED"), errors


def verify_live_loopback_extension_contract() -> list[str]:
    """Spin up real local LoopbackServer and test exact browser-extension/background.js HTTP contract."""
    errors: list[str] = []
    origin = "chrome-extension://abcdefghijklmnopabcdefghijklmnop"
    wrong_origin = "chrome-extension://zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
    token = "t" * 48
    wrong_token = "x" * 48
    queued: list[tuple[str, str | None]] = []

    server, thread = start_loopback_server(
        token,
        {origin},
        lambda url, filename: queued.append((url, filename)) or "local-job-1",
        port=0,
    )
    base = f"http://127.0.0.1:{server.server_port}"
    try:
        def send_post(
            body_bytes: bytes,
            hdrs: dict[str, str],
            path: str = "/download",
            host_override: str | None = None,
        ) -> tuple[int, dict[str, Any]]:
            req = urllib.request.Request(base + path, data=body_bytes, headers=hdrs, method="POST")  # noqa: S310
            if host_override is not None:
                req.add_header("Host", host_override)
            try:
                with urllib.request.urlopen(req, timeout=2) as resp:  # noqa: S310
                    return resp.status, json.loads(resp.read().decode("utf-8"))
            except urllib.error.HTTPError as exc:
                return exc.code, json.loads(exc.read().decode("utf-8"))

        valid_hdrs = {
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
            "Origin": origin,
        }

        # 1. Valid handoff payload matching browser-extension/background.js
        code, body = send_post(json.dumps({"url": "https://files.example.test/pkg.zip"}).encode(), valid_hdrs)
        if code != 202 or body.get("accepted") is not True or body.get("id") != "local-job-1":
            errors.append(f"Expected 202 accepted for valid extension handoff, got {code} {body}")
        if queued != [("https://files.example.test/pkg.zip", None)]:
            errors.append(f"Unexpected queued payload: {queued}")

        # 2. Hostile origin rejected (403)
        code, _ = send_post(
            json.dumps({"url": "https://files.example.test/pkg.zip"}).encode(),
            {**valid_hdrs, "Origin": wrong_origin},
        )
        if code != 403:
            errors.append(f"Expected 403 for hostile origin, got {code}")

        # 3. Wrong bearer token rejected (401)
        code, _ = send_post(
            json.dumps({"url": "https://files.example.test/pkg.zip"}).encode(),
            {**valid_hdrs, "Authorization": f"Bearer {wrong_token}"},
        )
        if code != 401:
            errors.append(f"Expected 401 for wrong token, got {code}")

        # 4. Non-JSON Content-Type rejected (415)
        code, _ = send_post(
            b'{"url":"https://files.example.test/pkg.zip"}',
            {**valid_hdrs, "Content-Type": "text/plain"},
        )
        if code != 415:
            errors.append(f"Expected 415 for text/plain Content-Type, got {code}")

        # 5. Credential-bearing URL rejected (400)
        code, _ = send_post(json.dumps({"url": "https://user:pass@files.example.test/a.zip"}).encode(), valid_hdrs)
        if code != 400:
            errors.append(f"Expected 400 for credential-bearing URL, got {code}")

        # 6. Non-HTTP(S) URL rejected (400)
        code, _ = send_post(json.dumps({"url": "file:///etc/passwd"}).encode(), valid_hdrs)
        if code != 400:
            errors.append(f"Expected 400 for file:// URL, got {code}")

        # 7. Oversized body (>16384 bytes) rejected (413)
        big = json.dumps({"url": "https://files.example.test/" + "a" * 17000}).encode()
        code, _ = send_post(big, valid_hdrs)
        if code != 413:
            errors.append(f"Expected 413 for oversized body, got {code}")

        # 8. Unknown path rejected (404)
        code, _ = send_post(json.dumps({"url": "https://files.example.test/pkg.zip"}).encode(), valid_hdrs, path="/other")
        if code != 404:
            errors.append(f"Expected 404 for unknown path, got {code}")
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=2)

    return errors


def run_all(repo_root: Path = ROOT) -> dict[str, Any]:
    migration_errors = verify_rust_migration_patch_covers_python_schema(repo_root)
    js_status, js_errors = verify_browser_extension_js_syntax(repo_root)
    loopback_errors = verify_live_loopback_extension_contract()
    all_errors = migration_errors + js_errors + loopback_errors
    return {
        "generated_at_utc": datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "migration_schema_compat": "PASSED" if not migration_errors else "FAILED",
        "browser_extension_js_syntax": js_status,
        "live_loopback_contract": "PASSED" if not loopback_errors else "FAILED",
        "errors": all_errors,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify Python 0.2.0 -> Rust 2.x migration compatibility, extension JS syntax, and live loopback contract.")
    parser.add_argument("--repo-root", type=Path, default=ROOT)
    args = parser.parse_args()
    result = run_all(args.repo_root)
    print(json.dumps(result, indent=2))
    return 1 if result["errors"] or result["browser_extension_js_syntax"] == "FAILED" else 0


if __name__ == "__main__":
    raise SystemExit(main())
