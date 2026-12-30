# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import hashlib
import os

import pytest
from conftest import PAYLOAD
from krb_downloader.engine.downloader import (
    DownloadError, HttpDownloader, resolve_conflict, safe_filename,
)

def test_segmented_download_is_exact(server, tmp_path):
    result = HttpDownloader(segments=4).download(server + "/file", tmp_path)
    assert result.name == "fixture.bin"
    assert result.read_bytes() == PAYLOAD

def test_single_stream_download(server, tmp_path):
    result = HttpDownloader(segments=1).download(server + "/file", tmp_path)
    assert result.read_bytes() == PAYLOAD

def test_filename_sanitisation():
    assert safe_filename("../../bad:name?.exe") == "bad_name_.exe"

def test_unsupported_scheme(tmp_path):
    with pytest.raises(DownloadError):
        HttpDownloader().download("magnet:?xt=urn:btih:example", tmp_path)

def test_skip_existing_file(server, tmp_path):
    existing = tmp_path / "fixture.bin"
    existing.write_bytes(b"preserve")
    assert HttpDownloader().download(server + "/file", tmp_path, conflict="skip").read_bytes() == b"preserve"

def test_server_ignoring_ranges_falls_back(server, tmp_path):
    result = HttpDownloader(segments=4).download(server + "/no-range", tmp_path)
    assert result.read_bytes() == PAYLOAD

def test_partial_segment_state_resumes_from_saved_offset(server, tmp_path):
    from conftest import RANGE_REQUESTS
    from krb_downloader.engine.state import save_state

    size = len(PAYLOAD)
    width = size // 4
    partial = 32 * 1024
    target = tmp_path / "fixture.bin"
    part = target.with_name(target.name + ".part")
    state_path = target.with_name(target.name + ".state.json")
    with part.open("wb") as stream:
        stream.truncate(size)
        stream.seek(0)
        stream.write(PAYLOAD[:width])
        stream.seek(width)
        stream.write(PAYLOAD[width:width + partial])
    save_state(state_path, {
        "url_hash": hashlib.sha256((server + "/file").encode("utf-8")).hexdigest(),
        "headers_hash": hashlib.sha256(b"").hexdigest(),
        "size": size,
        "etag": '"fixture-v1"',
        "last_modified": None,
        "segments": 4,
        "completed": [0],
        "segment_offsets": {"0": width, "1": partial},
        "downloaded": width + partial,
    })

    result = HttpDownloader(segments=4).download(server + "/file", tmp_path)
    assert result.read_bytes() == PAYLOAD
    assert f"bytes={width + partial}-{2 * width - 1}" in RANGE_REQUESTS


def test_http_url_with_embedded_credentials_is_rejected(tmp_path):
    from krb_downloader.engine.downloader import DownloadError, HttpDownloader
    import pytest

    with pytest.raises(DownloadError, match="credential-free"):
        HttpDownloader().download("https://user:secret@example.test/file.bin", tmp_path)

def test_redirect_is_followed(server, tmp_path):
    result = HttpDownloader(segments=4).download(server + "/redirect", tmp_path)
    assert result.read_bytes() == PAYLOAD


def test_http_429_respects_retry_after_and_retries(server, tmp_path):
    from conftest import Handler

    Handler.retry_remaining = 1
    result = HttpDownloader(segments=4, retries=2).download(server + "/retry-once", tmp_path)
    assert result.read_bytes() == PAYLOAD


def test_dropped_segment_connection_resumes_from_saved_chunk(server, tmp_path):
    from conftest import Handler, RANGE_REQUESTS

    Handler.drop_remaining = 1
    result = HttpDownloader(segments=4, retries=3, chunk_size=16 * 1024).download(
        server + "/drop-once", tmp_path
    )
    assert result.read_bytes() == PAYLOAD
    width = len(PAYLOAD) // 4
    assert any(int(value.split("=")[1].split("-")[0]) % width != 0
               for value in RANGE_REQUESTS if value != "bytes=0-0"), RANGE_REQUESTS

def test_sha256_integrity_check_accepts_matching_digest(server, tmp_path):
    import hashlib

    digest = hashlib.sha256(PAYLOAD).hexdigest()
    result = HttpDownloader(segments=4).download(
        server + "/file", tmp_path, sha256=digest
    )
    assert result.read_bytes() == PAYLOAD


def test_sha256_integrity_check_rejects_mismatch(server, tmp_path):
    with pytest.raises(DownloadError, match="SHA-256"):
        HttpDownloader(segments=4).download(server + "/file", tmp_path, sha256="0" * 64)
    assert not (tmp_path / "fixture.bin").exists()


def test_custom_http_header_is_sent(server, tmp_path):
    result = HttpDownloader(segments=4).download(
        server + "/requires-header", tmp_path,
        headers={"X-Download-Key": "fixture-secret"},
    )
    assert result.read_bytes() == PAYLOAD

def test_resume_state_never_persists_raw_url_or_headers(server, tmp_path):
    import json
    from conftest import Handler

    Handler.drop_remaining = 1
    with pytest.raises(DownloadError):
        HttpDownloader(segments=4, retries=0, chunk_size=16 * 1024).download(
            server + "/drop-once", tmp_path,
            headers={"Authorization": "Bearer secret-value"},
        )
    state_path = tmp_path / "fixture.bin.state.json"
    state = json.loads(state_path.read_text(encoding="utf-8"))
    assert "url" not in state
    assert "Authorization" not in str(state)
    assert state["url_hash"]
    assert state["headers_hash"]
    assert state["segment_offsets"]

def test_proxy_credentials_are_not_accepted():
    with pytest.raises(ValueError, match="credentials"):
        HttpDownloader(proxies={"http": "http://user:secret@proxy.example.test:8080"})


def test_application_user_agent_cannot_be_overridden(server, tmp_path):
    from conftest import USER_AGENTS

    with pytest.raises(DownloadError, match="User-Agent"):
        HttpDownloader(segments=2).download(
            server + "/file", tmp_path,
            headers={"User-Agent": "Impersonating-Browser/1.0"},
        )
    assert not USER_AGENTS
    HttpDownloader(segments=2).download(
        server + "/file", tmp_path, headers={"X-Client-Label": "KRB-test"}
    )
    assert USER_AGENTS
    assert all(value.startswith("KRB-DOWNLOADER/") for value in USER_AGENTS)


def test_cross_origin_redirect_drops_sensitive_headers():
    from urllib.request import Request
    from krb_downloader.engine.downloader import SafeRedirectHandler

    request = Request(
        "https://source.example.test/file",
        headers={
            "Authorization": "Bearer secret",
            "Cookie": "session=secret",
            "Proxy-Authorization": "Basic secret",
            "X-Trace": "keep",
        },
    )
    redirected = SafeRedirectHandler().redirect_request(
        request, None, 302, "Found", {}, "https://other.example.test/file"
    )
    assert redirected is not None
    assert "Authorization" not in redirected.headers
    assert "Cookie" not in redirected.headers
    assert "Proxy-Authorization" not in redirected.headers
    assert redirected.headers["X-trace"] == "keep"


def test_same_origin_redirect_keeps_authorization_header():
    from urllib.request import Request
    from krb_downloader.engine.downloader import SafeRedirectHandler

    request = Request("https://source.example.test/a", headers={"Authorization": "Bearer secret"})
    redirected = SafeRedirectHandler().redirect_request(
        request, None, 302, "Found", {}, "https://source.example.test/b"
    )
    assert redirected is not None
    assert redirected.headers["Authorization"] == "Bearer secret"

def test_same_origin_redirect_preserves_custom_header(server, tmp_path):
    result = HttpDownloader(segments=4).download(
        server + "/requires-header-redirect", tmp_path,
        headers={"X-Download-Key": "fixture-secret"},
    )
    assert result.read_bytes() == PAYLOAD


def test_cross_origin_redirect_strips_custom_headers(server, tmp_path):
    import threading
    from http.server import ThreadingHTTPServer

    from conftest import CUSTOM_HEADERS_SEEN, Handler

    second = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=second.serve_forever, daemon=True)
    Handler.cross_origin_target = f"http://127.0.0.1:{second.server_port}/public"
    thread.start()
    try:
        result = HttpDownloader(segments=4).download(
            server + "/cross-origin-redirect", tmp_path,
            headers={"X-Download-Key": "fixture-secret"},
        )
        assert result.read_bytes() == PAYLOAD
        assert CUSTOM_HEADERS_SEEN
        assert all(value is None for value in CUSTOM_HEADERS_SEEN)
    finally:
        second.shutdown()
        second.server_close()
        thread.join()
        Handler.cross_origin_target = None

@pytest.mark.parametrize("target", [
    "http://user:secret@other.example.test/file.bin",
    "ftp://other.example.test/file.bin",
    "https://other.example.test:invalid/file.bin",
])
def test_redirect_rejects_unsafe_target_urls(target):
    from urllib.request import Request
    from krb_downloader.engine.downloader import SafeRedirectHandler

    request = Request("https://source.example.test/file.bin")
    with pytest.raises(DownloadError, match="Redirect"):
        SafeRedirectHandler().redirect_request(
            request, None, 302, "Found", {}, target
        )


def test_https_redirect_cannot_downgrade_to_http():
    from urllib.request import Request
    from krb_downloader.engine.downloader import SafeRedirectHandler

    request = Request("https://source.example.test/file.bin")
    with pytest.raises(DownloadError, match="HTTPS-to-HTTP"):
        SafeRedirectHandler().redirect_request(
            request, None, 302, "Found", {}, "http://source.example.test/file.bin"
        )


def test_cross_origin_redirect_strips_auth_like_custom_headers():
    from urllib.request import Request
    from krb_downloader.engine.downloader import SafeRedirectHandler

    request = Request(
        "https://source.example.test/file",
        headers={
            "X-Api-Key": "secret",
            "X-Session-Id": "secret",
            "X-Trace-Id": "public",
        },
    )
    redirected = SafeRedirectHandler().redirect_request(
        request, None, 302, "Found", {}, "https://other.example.test/file"
    )
    assert redirected is not None
    assert "X-api-key" not in redirected.headers
    assert "X-session-id" not in redirected.headers
    assert redirected.headers["X-trace-id"] == "public"

@pytest.mark.parametrize("headers", [
    {"Range": "bytes=0-1"},
    {"Host": "attacker.example"},
    {"X-Test": "value\r\nInjected: yes"},
    {"Bad Header": "value"},
])
def test_invalid_or_transport_control_headers_are_rejected(server, tmp_path, headers):
    with pytest.raises(DownloadError):
        HttpDownloader(segments=4).download(server + "/file", tmp_path, headers=headers)

def test_windows_reserved_filenames_are_made_safe():
    assert safe_filename("CON.txt") == "_CON.txt"
    assert safe_filename("../NUL") == "_NUL"
    assert safe_filename("LPT1.log") == "_LPT1.log"

@pytest.mark.parametrize("headers", [
    {"Range": "bytes=0-1"},
    {"User-Agent": "Browser/1.0"},
    {"Host": "evil.example.test"},
    {"X-Test": "value\r\nInjected: yes"},
    {"X-Test": "a", "x-test": "b"},
    {"Transfer-Encoding": "chunked"},
    {"Accept-Encoding": "gzip"},
])
def test_download_rejects_invalid_or_transport_control_headers(server, tmp_path, headers):
    with pytest.raises(DownloadError, match="header|reserved|HTTP"):
        HttpDownloader().download(server + "/file", tmp_path, headers=headers)


def test_range_fallback_keeps_cross_origin_sensitive_headers_stripped(
    tmp_path, monkeypatch
):
    import krb_downloader.engine.downloader as module

    final_url = "https://cdn.example.test/file.bin"
    monkeypatch.setattr(module, "_probe", lambda *args, **kwargs: {
        "url": final_url, "size": 10, "ranges": True,
        "etag": '"cdn-v1"', "last_modified": None,
        "content_disposition": None, "content_type": "application/octet-stream",
    })
    downloader = HttpDownloader(segments=2)
    captured = {}

    def unsupported(*args, **kwargs):
        raise module._RangeUnsupported()

    def single(url, part, state, state_path, headers):
        captured.update(headers=headers, url=url)
        part.write_bytes(b"x" * 10)
        state["downloaded"] = 10

    monkeypatch.setattr(downloader, "_segmented", unsupported)
    monkeypatch.setattr(downloader, "_single", single)
    result = downloader.download(
        "https://origin.example.test/file.bin", tmp_path,
        headers={"Authorization": "Bearer secret", "X-Trace-Id": "trace"},
    )
    assert result.read_bytes() == b"x" * 10
    assert captured["url"] == final_url
    assert "Authorization" not in captured["headers"]
    assert captured["headers"]["X-Trace-Id"] == "trace"

def test_shared_conflict_resolution_policies(tmp_path):
    existing = tmp_path / "same.bin"
    existing.write_bytes(b"old")
    assert resolve_conflict(tmp_path, "same.bin", "skip") == existing
    assert resolve_conflict(tmp_path, "same.bin", "overwrite") == existing
    assert resolve_conflict(tmp_path, "same.bin", "rename").name == "same (1).bin"
    with pytest.raises(DownloadError):
        resolve_conflict(tmp_path, "same.bin", "ask")
    with pytest.raises(ValueError):
        resolve_conflict(tmp_path, "new.bin", "invalid")

def test_http_download_rejects_invalid_conflict_policy_when_target_is_absent(server, tmp_path):
    with pytest.raises(ValueError, match="conflict"):
        HttpDownloader().download(server + "/file", tmp_path, conflict="invalid")

@pytest.mark.parametrize("endpoint", ["/ignore-after-probe", "/wrong-range"])
def test_range_unsupported_after_probe_falls_back_to_single_stream(
    server, tmp_path, endpoint
):
    result = HttpDownloader(segments=4).download(server + endpoint, tmp_path)
    assert result.read_bytes() == PAYLOAD


def test_unknown_length_download_completes_without_fake_total(server, tmp_path):
    events = []
    result = HttpDownloader(segments=4, progress_callback=events.append).download(
        server + "/unknown-size", tmp_path
    )
    assert result.read_bytes() == PAYLOAD
    assert any(event.get("total") is None for event in events if event.get("status") == "downloading")
    assert all(event.get("eta_seconds") is None for event in events if event.get("status") == "downloading")


@pytest.mark.parametrize("endpoint, expected", [("/empty", b""), ("/tiny", b"x")])
def test_empty_and_single_byte_downloads(server, tmp_path, endpoint, expected):
    result = HttpDownloader(segments=8).download(server + endpoint, tmp_path)
    assert result.read_bytes() == expected


def test_changed_etag_discards_old_partial_state(server, tmp_path):
    from conftest import Handler, RANGE_REQUESTS
    from krb_downloader.engine.state import save_state

    size = len(PAYLOAD)
    width = size // 4
    target = tmp_path / "fixture.bin"
    part = target.with_name(target.name + ".part")
    state_path = target.with_name(target.name + ".state.json")
    with part.open("wb") as stream:
        stream.truncate(size)
        stream.write(PAYLOAD[:width // 2])
    save_state(state_path, {
        "url_hash": hashlib.sha256((server + "/file").encode("utf-8")).hexdigest(),
        "headers_hash": hashlib.sha256(b"").hexdigest(),
        "size": size,
        "etag": '"old-version"',
        "last_modified": None,
        "segments": 4,
        "completed": [],
        "segment_offsets": {"0": width // 2},
        "downloaded": width // 2,
    })
    Handler.etag_value = '"fixture-v2"'
    result = HttpDownloader(segments=4).download(server + "/file", tmp_path)
    assert result.read_bytes() == PAYLOAD
    assert f"bytes=0-{width - 1}" in RANGE_REQUESTS


def test_corrupted_resume_state_is_discarded(server, tmp_path):
    target = tmp_path / "fixture.bin"
    target.with_name(target.name + ".part").write_bytes(b"corrupt partial")
    target.with_name(target.name + ".state.json").write_text("{not json", encoding="utf-8")
    result = HttpDownloader(segments=4).download(server + "/file", tmp_path)
    assert result.read_bytes() == PAYLOAD


def test_insufficient_disk_space_fails_before_creating_partial(server, tmp_path, monkeypatch):
    import krb_downloader.engine.downloader as module
    from types import SimpleNamespace

    monkeypatch.setattr(module.shutil, "disk_usage", lambda _path: SimpleNamespace(free=1))
    with pytest.raises(DownloadError, match="disk space"):
        HttpDownloader().download(server + "/file", tmp_path)
    assert not (tmp_path / "fixture.bin.part").exists()


def test_cancelled_download_keeps_validator_backed_resume_state(server, tmp_path):
    downloader = HttpDownloader(segments=1, chunk_size=16 * 1024, retries=0)

    def cancel_after_first_chunk(event):
        if event.get("status") == "downloading":
            downloader.cancel()

    downloader.callback = cancel_after_first_chunk
    with pytest.raises(DownloadError, match="cancelled"):
        downloader.download(server + "/file", tmp_path)
    state_path = tmp_path / "fixture.bin.state.json"
    assert state_path.exists()
    state = __import__("json").loads(state_path.read_text(encoding="utf-8"))
    assert 0 < state["downloaded"] < len(PAYLOAD)
    result = HttpDownloader(segments=1).download(server + "/file", tmp_path)
    assert result.read_bytes() == PAYLOAD


def test_throttle_wait_is_interruptible_on_cancel(monkeypatch):
    downloader = HttpDownloader(rate_limiter=lambda _amount: 10.0)

    def cancel_during_sleep(_delay):
        downloader.cancel()

    monkeypatch.setattr("krb_downloader.engine.downloader.time.sleep", cancel_during_sleep)
    with pytest.raises(DownloadError, match="cancelled"):
        downloader._throttle(1024)


def test_retry_backoff_wait_is_interruptible_on_cancel(monkeypatch):
    downloader = HttpDownloader()

    def cancel_during_sleep(_delay):
        downloader.cancel()

    monkeypatch.setattr("krb_downloader.engine.downloader.time.sleep", cancel_during_sleep)
    with pytest.raises(DownloadError, match="cancelled"):
        downloader._sleep(30)

def test_conflict_policy_does_not_treat_existing_directory_as_a_file(tmp_path):
    directory_target = tmp_path / "folder.bin"
    directory_target.mkdir()
    with pytest.raises(DownloadError, match="directory"):
        resolve_conflict(tmp_path, "folder.bin", "skip")
    with pytest.raises(DownloadError, match="directory"):
        resolve_conflict(tmp_path, "folder.bin", "overwrite")
    assert resolve_conflict(tmp_path, "folder.bin", "rename").name == "folder (1).bin"

def test_progress_callbacks_are_coalesced_without_dropping_completion(monkeypatch):
    monkeypatch.setattr("krb_downloader.engine.downloader.time.monotonic", lambda: 10.0)
    events = []
    downloader = HttpDownloader(progress_callback=events.append)
    downloader._emit(status="downloading", downloaded=1, total=100)
    downloader._emit(status="downloading", downloaded=2, total=100)
    downloader._emit(status="downloading", downloaded=100, total=100)
    assert len(events) == 2
    assert events[-1]["downloaded"] == 100

def test_cleanup_partial_is_safe_before_metadata_probe(tmp_path):
    downloader = HttpDownloader()
    downloader.cancel()
    downloader.cleanup_partial()
    assert not list(tmp_path.iterdir())


def test_metadata_probe_retries_transient_oserror(monkeypatch):
    import krb_downloader.engine.downloader as module

    calls = []
    sleeps = []

    class Response:
        status = 206
        headers = {
            "Content-Range": "bytes 0-0/10",
            "Content-Length": "1",
            "ETag": '"probe-v1"',
        }

        def __enter__(self):
            return self

        def __exit__(self, *_args):
            return False

        def geturl(self):
            return "https://example.test/file.bin"

    def fake_open(*_args, **_kwargs):
        calls.append(True)
        if len(calls) == 1:
            raise OSError("temporary connection reset")
        return Response()

    monkeypatch.setattr(module, "_open", fake_open)
    info = module._probe(
        "https://example.test/file.bin", {}, 1, retries=1,
        sleep=sleeps.append,
    )
    assert len(calls) == 2
    assert sleeps == [0.5]
    assert info["size"] == 10
    assert info["ranges"] is True


def test_retry_after_http_date_is_honoured():
    import email.utils
    from datetime import UTC, datetime, timedelta
    from email.message import Message
    from urllib.error import HTTPError

    from krb_downloader.engine.downloader import _retry_delay

    headers = Message()
    headers["Retry-After"] = email.utils.format_datetime(
        datetime.now(UTC) + timedelta(seconds=3), usegmt=True
    )
    error = HTTPError("https://example.test/file", 429, "Too Many Requests", headers, None)
    delay = _retry_delay(error, 0)
    assert 0 <= delay <= 3.1


def test_invalid_segment_offsets_are_clamped_before_resume(server, tmp_path):
    import hashlib
    from krb_downloader.engine.state import save_state

    size = len(PAYLOAD)
    width = (size + 3) // 4
    target = tmp_path / "fixture.bin"
    part = target.with_name(target.name + ".part")
    state_path = target.with_name(target.name + ".state.json")
    with part.open("wb") as stream:
        stream.truncate(size)
    save_state(state_path, {
        "url_hash": hashlib.sha256((server + "/file").encode("utf-8")).hexdigest(),
        "headers_hash": hashlib.sha256(b"").hexdigest(),
        "size": size,
        "etag": '"fixture-v1"',
        "last_modified": None,
        "segments": 4,
        "completed": [0, 1, 2, 3],
        "segment_offsets": {
            "0": width + 999999, "1": -50, "2": "not-a-number", "3": True,
        },
        "downloaded": 0,
    })
    result = HttpDownloader(segments=4).download(server + "/file", tmp_path)
    assert result.read_bytes() == PAYLOAD

def test_encoded_http_response_is_rejected_to_preserve_byte_ranges(server, tmp_path):
    with pytest.raises(DownloadError, match="Encoded HTTP responses"):
        HttpDownloader().download(server + "/encoded", tmp_path)

def test_http_refuses_symlinked_partial_file(server, tmp_path):
    outside = tmp_path / "outside.bin"
    outside.write_bytes(b"do not overwrite")
    partial = tmp_path / "fixture.bin.part"
    try:
        partial.symlink_to(outside)
    except (OSError, NotImplementedError):
        pytest.skip("Symlink creation is not available on this platform")
    with pytest.raises(DownloadError, match="Unsafe partial"):
        HttpDownloader().download(server + "/file", tmp_path)
    assert outside.read_bytes() == b"do not overwrite"


def test_http_refuses_symlinked_state_file(server, tmp_path):
    outside = tmp_path / "outside.json"
    outside.write_text("{}", encoding="utf-8")
    state = tmp_path / "fixture.bin.state.json"
    try:
        state.symlink_to(outside)
    except (OSError, NotImplementedError):
        pytest.skip("Symlink creation is not available on this platform")
    with pytest.raises(DownloadError, match="Unsafe partial"):
        HttpDownloader().download(server + "/file", tmp_path)
    assert outside.read_text(encoding="utf-8") == "{}"


def test_http_refuses_hard_linked_partial_file(server, tmp_path):
    outside = tmp_path / "outside.bin"
    outside.write_bytes(b"do not overwrite")
    partial = tmp_path / "fixture.bin.part"
    try:
        os.link(outside, partial)
    except OSError:
        pytest.skip("Hard links are not available on this platform")
    with pytest.raises(DownloadError, match="hard-linked"):
        HttpDownloader().download(server + "/file", tmp_path)
    assert outside.read_bytes() == b"do not overwrite"
