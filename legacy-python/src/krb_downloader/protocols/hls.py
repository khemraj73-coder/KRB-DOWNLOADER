# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Plain, unencrypted HLS media-playlist downloader. DRM and live playlists are refused."""
from __future__ import annotations

import urllib.parse
import urllib.request
from pathlib import Path
from collections.abc import Callable

from krb_downloader._meta import __version__
from krb_downloader.engine.downloader import DownloadError, SafeRedirectHandler, ensure_safe_partial_paths, resolve_conflict

MAX_SEGMENTS = 10_000


def _request(url: str, timeout: float):
    # Callers restrict URLs to credential-free HTTP/HTTPS; SafeRedirectHandler enforces redirects.
    request = urllib.request.Request(url, headers={  # noqa: S310
        "Accept-Encoding": "identity",
        "User-Agent": f"KRB-DOWNLOADER/{__version__}",
    })
    opener = urllib.request.build_opener(SafeRedirectHandler())
    response = opener.open(request, timeout=timeout)
    encoding = response.headers.get("Content-Encoding", "identity").lower()
    if encoding not in {"", "identity"}:
        response.close()
        raise DownloadError("Encoded HLS responses are not supported.")
    return response


def parse_playlist(text: str, base_url: str) -> list[str]:
    try:
        base = urllib.parse.urlsplit(base_url)
        base_port = base.port
    except ValueError as exc:
        raise DownloadError("HLS playlist base URL is invalid.") from exc
    if (base.scheme.lower() not in {"http", "https"} or not base.hostname
            or base.username is not None or base.password is not None or base_port == 0):
        raise DownloadError("HLS playlist base URL must be credential-free HTTP or HTTPS.")
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if not lines or lines[0] != "#EXTM3U":
        raise DownloadError("This is not a valid HLS playlist.")
    if any(line.startswith("#EXT-X-STREAM-INF") or
           line.startswith("#EXT-X-I-FRAME-STREAM-INF") for line in lines):
        raise DownloadError("Master playlists are not supported; use a direct media playlist.")
    for line in lines:
        if line.startswith("#EXT-X-KEY:"):
            attributes = line.split(":", 1)[1].split(",")
            method = next((part.split("=", 1)[1].strip().strip('"')
                           for part in attributes if part.strip().upper().startswith("METHOD=")),
                          None)
            if method is None or method.upper() != "NONE":
                raise DownloadError("Encrypted or DRM-protected HLS is not supported.")
    if any(line.startswith("#EXT-X-SESSION-KEY") for line in lines):
        raise DownloadError("Encrypted or DRM-protected HLS is not supported.")
    if any(line.startswith((
        "#EXT-X-BYTERANGE", "#EXT-X-PART", "#EXT-X-PRELOAD-HINT",
        "#EXT-X-SERVER-CONTROL", "#EXT-X-RENDITION-REPORT", "#EXT-X-MEDIA:",
        "#EXT-X-PART-INF", "#EXT-X-SKIP", "#EXT-X-DEFINE",
    )) for line in lines):
        raise DownloadError("This HLS playlist uses an unsupported feature.")
    if any(line.startswith("#EXT-X-MAP:") for line in lines):
        raise DownloadError("HLS initialization maps are not supported by this transport.")
    if "#EXT-X-ENDLIST" not in lines:
        raise DownloadError("Live HLS playlists are not supported.")
    urls = []
    for line in lines[1:]:
        if line.startswith("#"):
            continue
        url = urllib.parse.urljoin(base_url, line)
        if (len(url) > 8192 or any(ord(char) < 32 or ord(char) == 127 for char in url)):
            raise DownloadError("HLS segment URL is invalid.")
        try:
            parsed = urllib.parse.urlsplit(url)
            port = parsed.port
        except ValueError as exc:
            raise DownloadError("HLS segment URL is invalid.") from exc
        if (parsed.scheme.lower() not in {"http", "https"} or not parsed.hostname
                or parsed.username is not None or parsed.password is not None
                or parsed.fragment or port == 0):
            raise DownloadError("HLS segments must use credential-free HTTP or HTTPS URLs.")
        if base.scheme.lower() == "https" and parsed.scheme.lower() != "https":
            raise DownloadError("HTTPS playlists cannot reference insecure HTTP segments.")
        urls.append(url)
        if len(urls) > MAX_SEGMENTS:
            raise DownloadError(f"HLS playlists are limited to {MAX_SEGMENTS} media segments.")
    if not urls:
        raise DownloadError("The HLS playlist contains no media segments.")
    return urls


class HLSDownloader:
    def __init__(self, timeout: float = 30,
                 progress: Callable[[dict], None] | None = None) -> None:
        self.timeout = timeout
        self.progress = progress

    def download(self, playlist_url: str, directory: Path | str,
                 filename: str | None = None, conflict: str = "rename") -> Path:
        if (not isinstance(playlist_url, str) or len(playlist_url) > 8192
                or any(ord(char) < 32 or ord(char) == 127 for char in playlist_url)):
            raise DownloadError("HLS playlist URL is invalid.")
        try:
            parsed = urllib.parse.urlsplit(playlist_url)
            port = parsed.port
        except ValueError as exc:
            raise DownloadError("HLS playlist URL is invalid.") from exc
        if (parsed.scheme.lower() not in {"http", "https"} or not parsed.hostname
                or parsed.username is not None or parsed.password is not None or port == 0):
            raise DownloadError("HLS playlist URL must be credential-free HTTP or HTTPS.")
        with _request(playlist_url, self.timeout) as response:
            raw = response.read(5 * 1024 * 1024 + 1)
            if len(raw) > 5 * 1024 * 1024:
                raise DownloadError("HLS playlist exceeds the 5 MiB safety limit.")
            final_url = response.geturl()
        urls = parse_playlist(raw.decode("utf-8-sig"), final_url)
        directory = Path(directory).expanduser().resolve()
        directory.mkdir(parents=True, exist_ok=True)
        name = filename or (Path(urllib.parse.urlsplit(final_url).path).stem + ".ts")
        target = resolve_conflict(directory, name, conflict)
        if conflict == "skip" and target.exists():
            return target
        part = target.with_name(target.name + ".part")
        ensure_safe_partial_paths(part)
        downloaded = 0
        try:
            with part.open("wb") as output:
                for index, url in enumerate(urls, start=1):
                    with _request(url, self.timeout) as response:
                        while True:
                            chunk = response.read(256 * 1024)
                            if not chunk:
                                break
                            output.write(chunk)
                            downloaded += len(chunk)
                    if self.progress:
                        self.progress({"status": "downloading", "segment": index,
                                       "segments": len(urls), "downloaded": downloaded})
            part.replace(target)
        except BaseException:
            part.unlink(missing_ok=True)
            raise
        if self.progress:
            self.progress({"status": "completed", "path": str(target),
                           "downloaded": downloaded, "segments": len(urls)})
        return target
