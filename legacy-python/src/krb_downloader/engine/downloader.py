# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Segmented direct HTTP/HTTPS downloader with polite retries and safe resume."""
from __future__ import annotations

import concurrent.futures
import email.message
import hashlib
import hmac
import http.client
import email.utils
from datetime import UTC, datetime
import math
import os
import queue
import re
import shutil
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from collections.abc import Callable

from krb_downloader._meta import __version__
from .speed import SpeedMeter
from .state import load_state, save_state


class DownloadError(Exception):
    """A download could not be completed safely."""


class SafeRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Drop credential-bearing headers when a redirect crosses origins."""

    _SENSITIVE = {"authorization", "cookie", "cookie2", "proxy-authorization"}
    _SENSITIVE_MARKERS = ("auth", "token", "secret", "key", "password", "credential", "session")

    @classmethod
    def _is_sensitive(cls, name: str) -> bool:
        normalized = name.lower().replace("_", "-")
        return (normalized in cls._SENSITIVE
                or any(marker in normalized for marker in cls._SENSITIVE_MARKERS))

    @staticmethod
    def _origin(url: str) -> tuple[str, str, int | None]:
        parsed = urllib.parse.urlsplit(url)
        default_port = 443 if parsed.scheme.lower() == "https" else 80
        port = parsed.port
        return parsed.scheme.lower(), (parsed.hostname or "").lower(), default_port if port is None else port

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        try:
            source = urllib.parse.urlsplit(req.full_url)
            target = urllib.parse.urlsplit(newurl)
            _ = target.port
        except ValueError as exc:
            raise DownloadError("Redirect URL is invalid.") from exc
        if (target.scheme.lower() not in {"http", "https"} or not target.hostname
                or target.username is not None or target.password is not None):
            raise DownloadError("Redirect target must be a credential-free HTTP/HTTPS URL.")
        if source.scheme.lower() == "https" and target.scheme.lower() != "https":
            raise DownloadError("HTTPS-to-HTTP redirects are blocked to protect transport security.")
        redirected = super().redirect_request(req, fp, code, msg, headers, newurl)
        if redirected is None or self._origin(req.full_url) == self._origin(newurl):
            return redirected
        for collection in (redirected.headers, redirected.unredirected_hdrs):
            for name in list(collection):
                if self._is_sensitive(name):
                    del collection[name]
        return redirected


def safe_filename(name: str) -> str:
    name = name.replace("\\", "/").split("/")[-1]
    name = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", name).strip(" .")
    stem = name.split(".", 1)[0].rstrip(" .").upper()
    reserved = {"CON", "PRN", "AUX", "NUL"} | {
        f"{prefix}{number}" for prefix in ("COM", "LPT") for number in range(1, 10)
    }
    if stem in reserved:
        name = f"_{name}"
    return (name or "download")[:240]


def ensure_safe_partial_paths(part_path: Path, state_path: Path | None = None) -> None:
    """Refuse pre-planted symlinks, directories and hard-linked partial files."""
    for path in (part_path, state_path):
        if path is None:
            continue
        if path.is_symlink() or path.is_dir():
            raise DownloadError(f"Unsafe partial download path: {path.name}")
    if part_path.exists() and part_path.stat().st_nlink > 1:
        raise DownloadError("Refusing to write through a hard-linked partial file.")


def resolve_conflict(directory: Path, filename: str, conflict: str = "rename") -> Path:
    if conflict not in {"rename", "overwrite", "skip", "ask"}:
        raise ValueError("conflict must be ask, rename, overwrite, or skip")
    target = Path(directory) / safe_filename(filename)
    if target.is_dir() and conflict != "rename":
        raise DownloadError(f"Destination is a directory, not a file: {target}")
    if not target.exists() or conflict == "overwrite":
        return target
    if conflict == "skip":
        return target
    if conflict == "ask":
        raise DownloadError(f"File already exists: {target}")
    if conflict != "rename":
        raise ValueError("conflict must be ask, rename, overwrite, or skip")
    stem, suffix = target.stem, target.suffix
    number = 1
    while target.exists():
        target = target.with_name(f"{stem} ({number}){suffix}")
        number += 1
    return target


def _validate_headers(headers: dict[str, str] | None) -> dict[str, str]:
    if headers is None:
        return {}
    if not isinstance(headers, dict) or len(headers) > 100:
        raise DownloadError("Invalid HTTP headers.")
    reserved = {
        "host", "range", "if-range", "content-length", "transfer-encoding",
        "connection", "proxy-connection", "proxy-authorization", "user-agent",
        "keep-alive", "te", "trailer", "upgrade", "expect", "accept-encoding",
    }
    validated = {}
    seen = set()
    total = 0
    for name, value in headers.items():
        if not isinstance(name, str) or not isinstance(value, str):
            raise DownloadError("HTTP header names and values must be strings.")
        lowered = name.lower()
        if (not re.fullmatch(r"[!#$%&'*+.^_`|~0-9A-Za-z-]+", name)
                or lowered in reserved or lowered in seen):
            raise DownloadError(f"Invalid or reserved HTTP header: {name!r}")
        if len(value) > 8192 or any(ord(char) < 32 or ord(char) == 127 for char in value):
            raise DownloadError(f"Invalid HTTP header value for {name!r}")
        total += len(name) + len(value)
        if total > 32768:
            raise DownloadError("HTTP headers exceed the maximum allowed size.")
        seen.add(lowered)
        validated[name] = value
    return validated


def _open(url: str, headers: dict[str, str] | None = None, timeout: float = 30,
          opener=None):
    merged = {
        "Accept-Encoding": "identity",
        **(headers or {}),
        "User-Agent": f"KRB-DOWNLOADER/{__version__}",
    }
    # Scheme is restricted to HTTP/HTTPS by callers and SafeRedirectHandler.
    request = urllib.request.Request(url, headers=merged)  # noqa: S310
    return opener.open(request, timeout=timeout) if opener else urllib.request.urlopen(  # noqa: S310
        request, timeout=timeout
    )


def _retry_delay(exc: Exception, attempt: int) -> float:
    if isinstance(exc, urllib.error.HTTPError):
        value = exc.headers.get("Retry-After")
        if value:
            try:
                return min(300.0, max(0.0, float(value)))
            except ValueError:
                try:
                    retry_at = email.utils.parsedate_to_datetime(value)
                    if retry_at.tzinfo is None:
                        retry_at = retry_at.replace(tzinfo=UTC)
                    delay = (retry_at - datetime.now(UTC)).total_seconds()
                    return min(300.0, max(0.0, delay))
                except (TypeError, ValueError, OverflowError):
                    pass
        if exc.code not in (408, 425, 429, 500, 502, 503, 504):
            raise DownloadError(f"HTTP {exc.code}: {exc.reason}") from exc
    return min(30.0, 0.5 * (2 ** attempt))


def _read_chunk(response, amount: int) -> tuple[bytes, bool]:
    try:
        return response.read(amount), False
    except http.client.IncompleteRead as exc:
        return exc.partial, True


def _probe(url: str, headers: dict[str, str] | None, timeout: float,
           retries: int = 5, opener=None, sleep: Callable[[float], None] = time.sleep) -> dict:
    request_headers = dict(headers or {})
    request_headers["Range"] = "bytes=0-0"
    for attempt in range(retries + 1):
        try:
            with _open(url, request_headers, timeout, opener) as response:
                encoding = response.headers.get("Content-Encoding", "identity").lower()
                if encoding not in {"", "identity"}:
                    raise DownloadError("Encoded HTTP responses are not supported.")
                content_range = response.headers.get("Content-Range", "")
                match = re.fullmatch(r"bytes 0-0/(\d+)", content_range)
                length = response.headers.get("Content-Length")
                size = (int(match.group(1)) if response.status == 206 and match else
                        int(length) if response.status == 200 and length else None)
                return {
                    "url": response.geturl(), "size": size,
                    "ranges": response.status == 206 and match is not None,
                    "etag": response.headers.get("ETag"),
                    "last_modified": response.headers.get("Last-Modified"),
                    "content_disposition": response.headers.get("Content-Disposition"),
                    "content_type": response.headers.get("Content-Type"),
                }
        except urllib.error.HTTPError as exc:
            if exc.code in (405, 416):
                break
            if attempt >= retries:
                raise DownloadError(f"Metadata request failed: HTTP {exc.code}") from exc
            sleep(_retry_delay(exc, attempt))
        except (OSError, TimeoutError) as exc:
            if attempt >= retries:
                raise DownloadError(f"Metadata request failed: {exc}") from exc
            sleep(_retry_delay(exc, attempt))
    with _open(url, headers, timeout, opener) as response:
        encoding = response.headers.get("Content-Encoding", "identity").lower()
        if encoding not in {"", "identity"}:
            raise DownloadError("Encoded HTTP responses are not supported.")
        length = response.headers.get("Content-Length")
        return {
            "url": response.geturl(), "size": int(length) if length else None,
            "ranges": False, "etag": response.headers.get("ETag"),
            "last_modified": response.headers.get("Last-Modified"),
            "content_disposition": response.headers.get("Content-Disposition"),
            "content_type": response.headers.get("Content-Type"),
        }

class HttpDownloader:
    """Download direct HTTP(S) files. Events are dictionaries placed on a queue."""

    def __init__(self, segments: int = 8, retries: int = 5, timeout: float = 30,
                 chunk_size: int = 256 * 1024, event_queue: queue.Queue | None = None,
                 progress_callback: Callable[[dict], None] | None = None,
                 rate_limiter: Callable[[int], float] | None = None,
                 proxies: dict[str, str] | None = None) -> None:
        if not 1 <= segments <= 32:
            raise ValueError("segments must be between 1 and 32")
        self.segments, self.retries, self.timeout = segments, retries, timeout
        self.chunk_size, self.events, self.callback = chunk_size, event_queue, progress_callback
        self.rate_limiter = rate_limiter
        if proxies is not None:
            if not isinstance(proxies, dict) or not set(proxies).issubset({"http", "https"}):
                raise ValueError("Proxy mapping must contain only http and/or https.")
            for proxy in proxies.values():
                try:
                    parsed_proxy = urllib.parse.urlsplit(proxy)
                    _proxy_port = parsed_proxy.port
                except (TypeError, ValueError) as exc:
                    raise ValueError("Invalid proxy URL.") from exc
                if (parsed_proxy.scheme.lower() not in {"http", "https"}
                        or not parsed_proxy.hostname or parsed_proxy.username is not None
                        or parsed_proxy.password is not None or parsed_proxy.query
                        or parsed_proxy.fragment):
                    raise ValueError("Proxy credentials are not accepted; use credential-free HTTP/HTTPS URLs.")
        handlers = [SafeRedirectHandler()]
        if proxies is not None:
            handlers.insert(0, urllib.request.ProxyHandler(proxies))
        self.opener = urllib.request.build_opener(*handlers)
        self._cancel, self._pause = threading.Event(), threading.Event()
        self._pause.set()
        self._lock = threading.Lock()
        self._downloaded = 0
        self._segment_progress: dict[int, int] = {}
        self._part_path: Path | None = None
        self._state_path: Path | None = None
        self._meter = SpeedMeter()
        self._last_progress_emit = float("-inf")
        self._pending_progress: dict | None = None
        self._progress_interval = 0.1

    def pause(self) -> None:
        self._pause.clear()

    def resume(self) -> None:
        self._pause.set()

    def cancel(self) -> None:
        self._cancel.set()
        self._pause.set()

    def cleanup_partial(self) -> None:
        """Remove an explicitly cancelled transfer's partial data and resume state."""
        for path in (self._part_path, self._state_path):
            if path is not None:
                path.unlink(missing_ok=True)

    def _wait(self) -> None:
        while not self._pause.wait(0.2):
            if self._cancel.is_set():
                raise DownloadError("Download cancelled.")
        if self._cancel.is_set():
            raise DownloadError("Download cancelled.")

    def _sleep(self, delay: float) -> None:
        deadline = time.monotonic() + max(0.0, delay)
        while True:
            self._wait()
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                return
            time.sleep(min(0.2, remaining))

    def _throttle(self, amount: int) -> None:
        self._wait()
        if self.rate_limiter is not None:
            self._sleep(max(0.0, float(self.rate_limiter(amount))))

    def _deliver_event(self, data: dict) -> None:
        event = {"time": time.time(), **data}
        if self.events is not None:
            self.events.put(event)
        if self.callback:
            self.callback(event)

    def _emit(self, **data) -> None:
        if data.get("status") == "downloading":
            now = time.monotonic()
            total = data.get("total")
            is_final_progress = total is not None and data.get("downloaded", 0) >= total
            if now - self._last_progress_emit < self._progress_interval and not is_final_progress:
                self._pending_progress = data
                return
            self._pending_progress = None
            self._last_progress_emit = now
            self._deliver_event(data)
            return
        if self._pending_progress is not None:
            pending = self._pending_progress
            self._pending_progress = None
            self._last_progress_emit = time.monotonic()
            self._deliver_event(pending)
        self._deliver_event(data)

    @staticmethod
    def _remote_name(info: dict) -> str:
        disposition = info.get("content_disposition")
        if disposition:
            message = email.message.Message()
            message["content-disposition"] = disposition
            filename = message.get_filename()
            if filename:
                return filename
        return Path(urllib.parse.unquote(urllib.parse.urlsplit(info["url"]).path)).name or "download"

    def download(self, url: str, directory: Path | str, filename: str | None = None,
                 conflict: str = "rename", headers: dict[str, str] | None = None,
                 resume: bool = True, sha256: str | None = None) -> Path:
        if (not isinstance(url, str) or len(url) > 8192
                or any(ord(char) < 32 or ord(char) == 127 for char in url)):
            raise DownloadError("Invalid download URL.")
        try:
            parsed_url = urllib.parse.urlsplit(url)
            _port = parsed_url.port
        except ValueError as exc:
            raise DownloadError("Invalid download URL.") from exc
        if (parsed_url.scheme.lower() not in {"http", "https"} or not parsed_url.hostname
                or parsed_url.username is not None or parsed_url.password is not None):
            raise DownloadError("Use a credential-free direct HTTP/HTTPS URL.")
        headers = _validate_headers(headers)
        self._wait()
        directory = Path(directory).expanduser().resolve()
        directory.mkdir(parents=True, exist_ok=True)
        info = _probe(url, headers, self.timeout, self.retries, self.opener, self._sleep)
        target = resolve_conflict(
            directory, filename or self._remote_name(info), conflict
        )
        if conflict == "skip" and target.exists():
            return target
        part = target.with_name(target.name + ".part")
        state_path = target.with_name(target.name + ".state.json")
        self._part_path, self._state_path = part, state_path
        ensure_safe_partial_paths(part, state_path)
        effective_headers = dict(headers or {})
        if SafeRedirectHandler._origin(url) != SafeRedirectHandler._origin(info["url"]):
            effective_headers = {
                key: value for key, value in effective_headers.items()
                if not SafeRedirectHandler._is_sensitive(key)
            }
        # The probe already followed redirects; subsequent segment requests go
        # directly to the final URL, so apply the same cross-origin policy here.
        headers = effective_headers
        identity = {
            "url_hash": hashlib.sha256(info["url"].encode("utf-8")).hexdigest(),
            "headers_hash": hashlib.sha256("\n".join(
                f"{key.lower()}:{value}" for key, value in sorted(effective_headers.items())
            ).encode("utf-8")).hexdigest(),
            "size": info.get("size"),
            "etag": info.get("etag"),
            "last_modified": info.get("last_modified"),
            "segments": self.segments,
        }
        state = {}
        if resume and part.exists() and state_path.exists():
            try:
                candidate = load_state(state_path)
                has_validator = bool(identity.get("etag") or identity.get("last_modified"))
                candidate_downloaded = int(candidate.get("downloaded", 0))
                if (has_validator
                        and all(candidate.get(key) == value for key, value in identity.items())
                        and 0 <= candidate_downloaded
                        and (info["size"] is None or candidate_downloaded <= info["size"])
                        and part.stat().st_size >= candidate_downloaded):
                    state = candidate
            except (OSError, TypeError, ValueError):
                pass
        if not state:
            part.unlink(missing_ok=True)
            if info["size"] is not None:
                if shutil.disk_usage(directory).free < info["size"]:
                    raise DownloadError("Not enough free disk space.")
                with part.open("wb") as stream:
                    stream.truncate(info["size"])
            state = {**identity, "completed": [], "segment_offsets": {}, "downloaded": 0}
            save_state(state_path, state)
        self._meter = SpeedMeter()
        self._downloaded = int(state.get("downloaded", 0))
        if info["size"] is None or not info["ranges"] or self.segments == 1:
            self._single(info["url"], part, state, state_path, effective_headers)
        else:
            try:
                self._segmented(info["url"], part, state, state_path, effective_headers)
            except _RangeUnsupported:
                part.unlink(missing_ok=True)
                with part.open("wb") as stream:
                    stream.truncate(info["size"])
                state.update(completed=[], segment_offsets={}, downloaded=0)
                self._single(info["url"], part, state, state_path, effective_headers)
        if info["size"] is not None and int(state.get("downloaded", 0)) != info["size"]:
            raise DownloadError("Download is incomplete; the verified byte count does not match the server.")
        if sha256 is not None:
            with part.open("rb") as stream:
                actual = hashlib.file_digest(stream, "sha256").hexdigest()
            if not hmac.compare_digest(actual.lower(), sha256.lower()):
                part.unlink(missing_ok=True)
                state_path.unlink(missing_ok=True)
                raise DownloadError("SHA-256 checksum does not match.")
        os.replace(part, target)
        state_path.unlink(missing_ok=True)
        self._emit(status="completed", path=str(target), downloaded=target.stat().st_size,
                   total=info["size"])
        return target

    def _save(self, path: Path, state_path: Path, state: dict) -> None:
        save_state(state_path, state)

    def _single(self, url: str, part: Path, state: dict, state_path: Path,
                headers: dict | None) -> None:
        offset = int(state.get("downloaded", 0)) if part.exists() else 0
        for attempt in range(self.retries + 1):
            try:
                request_headers = dict(headers or {})
                if offset:
                    request_headers["Range"] = f"bytes={offset}-"
                    validator = state.get("etag") or state.get("last_modified")
                    if validator:
                        request_headers["If-Range"] = validator
                with _open(url, request_headers, self.timeout, self.opener) as response:
                    encoding = response.headers.get("Content-Encoding", "identity").lower()
                    if encoding not in {"", "identity"}:
                        raise DownloadError("Encoded HTTP responses are not supported.")
                    if offset and response.status != 206:
                        offset = 0
                        state["downloaded"] = 0
                    if offset and response.status == 206:
                        content_range = response.headers.get("Content-Range", "")
                        if not content_range.startswith(f"bytes {offset}-"):
                            raise DownloadError("Server returned an invalid resume range.")
                    with part.open("r+b" if part.exists() else "wb") as output:
                        if offset == 0:
                            output.seek(0)
                            output.truncate(0)
                        else:
                            output.seek(offset)
                        while True:
                            self._wait()
                            data, dropped = _read_chunk(response, self.chunk_size)
                            if not data:
                                if dropped:
                                    raise ConnectionError("Connection dropped during download.")
                                break
                            self._throttle(len(data))
                            output.write(data)
                            output.flush()
                            os.fsync(output.fileno())
                            offset += len(data)
                            with self._lock:
                                self._meter.add(len(data))
                            state["downloaded"] = offset
                            self._save(part, state_path, state)
                            if dropped:
                                raise ConnectionError("Connection dropped during download.")
                            metrics = self._meter.snapshot(
                                None if state.get("size") is None else state["size"] - offset)
                            self._emit(status="downloading", downloaded=offset, total=state.get("size"),
                                       speed=metrics.current_bps, average_speed=metrics.average_bps,
                                       ema_speed=metrics.ema_bps, eta_seconds=metrics.eta_seconds)
                return
            except Exception as exc:
                if isinstance(exc, DownloadError) or self._cancel.is_set() or attempt == self.retries:
                    raise DownloadError(str(exc)) from exc
                self._sleep(_retry_delay(exc, attempt))

    def _segmented(self, url: str, part: Path, state: dict, state_path: Path,
                   headers: dict | None) -> None:
        size = int(state["size"])
        if size == 0:
            state["downloaded"] = 0
            return
        count = min(self.segments, size)
        width = math.ceil(size / count)
        completed = set()
        raw_completed = state.get("completed", [])
        if isinstance(raw_completed, list):
            for value in raw_completed:
                if type(value) is int and 0 <= value < count:
                    completed.add(value)
        stored_offsets = state.get("segment_offsets", {})
        if not isinstance(stored_offsets, dict):
            stored_offsets = {}
        self._segment_progress = {}
        for index in range(count):
            segment_length = min(size - index * width, width)
            raw_offset = stored_offsets.get(str(index), 0)
            stored = raw_offset if type(raw_offset) is int else 0
            if stored < 0 or stored > segment_length:
                stored = 0
            if index in completed and stored == segment_length:
                stored = segment_length
            self._segment_progress[index] = stored
            if stored == segment_length:
                completed.add(index)
            else:
                completed.discard(index)
        self._downloaded = sum(self._segment_progress.values())
        state["completed"] = sorted(completed)
        state["segment_offsets"] = {
            str(index): value for index, value in self._segment_progress.items() if value
        }
        state["downloaded"] = self._downloaded
        with self._lock:
            self._save(part, state_path, state)

        def worker(index: int) -> None:
            start = index * width
            end = min(size - 1, (index + 1) * width - 1)
            if index in completed or start > end:
                return
            for attempt in range(self.retries + 1):
                with self._lock:
                    received = self._segment_progress[index]
                request_start = start + received
                if request_start > end:
                    return
                try:
                    req_headers = dict(headers or {})
                    req_headers["Range"] = f"bytes={request_start}-{end}"
                    validator = state.get("etag") or state.get("last_modified")
                    if validator:
                        req_headers["If-Range"] = validator
                    with _open(url, req_headers, self.timeout, self.opener) as response:
                        encoding = response.headers.get("Content-Encoding", "identity").lower()
                        if encoding not in {"", "identity"}:
                            raise DownloadError("Encoded HTTP responses are not supported.")
                        if response.status != 206:
                            raise _RangeUnsupported()
                        match = re.fullmatch(
                            r"bytes (\d+)-(\d+)/(\d+)",
                            response.headers.get("Content-Range", ""),
                        )
                        if not match or tuple(map(int, match.groups())) != (request_start, end, size):
                            raise _RangeUnsupported()
                        segment_started = time.monotonic()
                        with part.open("r+b") as output:
                            output.seek(request_start)
                            while received < end - start + 1:
                                self._wait()
                                data, dropped = _read_chunk(response, min(
                                    self.chunk_size, end - start + 1 - received
                                ))
                                if not data:
                                    raise ConnectionError("Connection dropped during segment.")
                                self._throttle(len(data))
                                output.write(data)
                                output.flush()
                                os.fsync(output.fileno())
                                received += len(data)
                                with self._lock:
                                    self._segment_progress[index] = received
                                    self._downloaded = sum(self._segment_progress.values())
                                    self._meter.add(len(data))
                                    state["segment_offsets"] = {
                                        str(key): value for key, value in self._segment_progress.items()
                                        if value
                                    }
                                    state["downloaded"] = self._downloaded
                                    downloaded = self._downloaded
                                    self._save(part, state_path, state)
                                    if dropped:
                                        raise ConnectionError("Connection dropped during segment.")
                                    metrics = self._meter.snapshot(size - downloaded)
                                elapsed = max(time.monotonic() - segment_started, 1e-9)
                                self._emit(
                                    status="downloading", segment=index, segment_bytes=received,
                                    downloaded=downloaded, total=size, speed=metrics.current_bps,
                                    average_speed=metrics.average_bps, ema_speed=metrics.ema_bps,
                                    eta_seconds=metrics.eta_seconds,
                                    segment_speed=received / elapsed,
                                )
                    with self._lock:
                        completed.add(index)
                        state["completed"] = sorted(completed)
                        self._save(part, state_path, state)
                    return
                except _RangeUnsupported:
                    raise
                except Exception as exc:
                    if isinstance(exc, DownloadError) or self._cancel.is_set() or attempt == self.retries:
                        raise DownloadError(str(exc)) from exc
                    self._sleep(_retry_delay(exc, attempt))

        with concurrent.futures.ThreadPoolExecutor(max_workers=count) as pool:
            futures = [pool.submit(worker, index) for index in range(count)]
            for future in concurrent.futures.as_completed(futures):
                future.result()


class _RangeUnsupported(Exception):
    pass
