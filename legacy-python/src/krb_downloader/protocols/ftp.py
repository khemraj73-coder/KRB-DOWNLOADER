# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""FTP and certificate-verified explicit FTPS file transfers."""
from __future__ import annotations

import ftplib
import ssl
import urllib.parse
from pathlib import Path
from collections.abc import Callable

from krb_downloader.engine.downloader import DownloadError, ensure_safe_partial_paths, resolve_conflict


class FTPDownloader:
    def __init__(self, timeout: float = 30,
                 progress: Callable[[dict], None] | None = None) -> None:
        self.timeout = timeout
        self.progress = progress

    def download(self, url: str, directory: Path | str,
                 filename: str | None = None, allow_plaintext: bool = False,
                 conflict: str = "rename") -> Path:
        if (not isinstance(url, str) or len(url) > 8192
                or any(ord(char) < 32 or ord(char) == 127 for char in url)):
            raise DownloadError("Invalid FTP URL.")
        try:
            parsed = urllib.parse.urlsplit(url)
            port = parsed.port
        except ValueError as exc:
            raise DownloadError("FTP URL is invalid.") from exc
        if port == 0:
            raise DownloadError("FTP port must be between 1 and 65535.")
        scheme = parsed.scheme.lower()
        if (scheme not in {"ftp", "ftps"} or not parsed.hostname
                or parsed.query or parsed.fragment):
            raise DownloadError("FTP URL must use ftp:// or ftps:// and identify a file.")
        if scheme == "ftp" and not allow_plaintext:
            raise DownloadError("Plain FTP is unencrypted. Explicitly enable it to continue.")
        remote_path = urllib.parse.unquote(parsed.path)
        if (not remote_path or remote_path.endswith("/")
                or any(ord(char) < 32 or ord(char) == 127 for char in remote_path)):
            raise DownloadError("FTP URL must identify a file.")
        directory = Path(directory).expanduser().resolve()
        directory.mkdir(parents=True, exist_ok=True)
        target = resolve_conflict(directory, filename or Path(remote_path).name, conflict)
        if conflict == "skip" and target.exists():
            return target
        part = target.with_name(target.name + ".part")
        ensure_safe_partial_paths(part)
        user = urllib.parse.unquote(parsed.username or "anonymous")
        password = urllib.parse.unquote(parsed.password or "anonymous@")
        if (len(user) > 256 or len(password) > 1024
                or len(remote_path) > 4096
                or any(ord(char) < 32 or ord(char) == 127 for char in user + password)):
            raise DownloadError("FTP credentials or remote path exceed safe limits.")
        # FTPS enforces verified TLS and protected data channels; plain FTP
        # reaches this line only when allow_plaintext=True was explicitly passed.
        client = (ftplib.FTP_TLS(context=ssl.create_default_context())  # noqa: S321
                  if scheme == "ftps" else ftplib.FTP())  # noqa: S321
        transferred = 0
        try:
            client.connect(parsed.hostname, port or 21, timeout=self.timeout)
            client.login(user, password)
            if scheme == "ftps":
                client.prot_p()
            try:
                total = client.size(remote_path)
            except ftplib.all_errors:
                total = None
            # FTP SIZE alone is not a stable validator. Restart rather than
            # append to a partial file that may belong to a changed remote object.
            transferred = 0
            with part.open("wb") as output:
                def write_chunk(chunk: bytes) -> None:
                    nonlocal transferred
                    output.write(chunk)
                    transferred += len(chunk)
                    if self.progress:
                        self.progress({"status": "downloading", "downloaded": transferred,
                                       "total": total})
                client.retrbinary(f"RETR {remote_path}", write_chunk,
                                  blocksize=256 * 1024)
            if total is not None and part.stat().st_size != total:
                raise DownloadError("FTP transfer size does not match the server.")
            part.replace(target)
        except BaseException:
            part.unlink(missing_ok=True)
            raise
        finally:
            try:
                client.quit()
            except ftplib.all_errors:
                client.close()
        if self.progress:
            self.progress({"status": "completed", "path": str(target),
                           "downloaded": target.stat().st_size, "total": total})
        return target
