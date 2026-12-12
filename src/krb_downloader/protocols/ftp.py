# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""FTP and certificate-verified explicit FTPS file transfers."""
from __future__ import annotations

import ftplib
import ssl
import urllib.parse
from pathlib import Path
from collections.abc import Callable

from krb_downloader.engine.downloader import DownloadError, safe_filename


class FTPDownloader:
    def __init__(self, timeout: float = 30,
                 progress: Callable[[dict], None] | None = None) -> None:
        self.timeout = timeout
        self.progress = progress

    def download(self, url: str, directory: Path | str,
                 filename: str | None = None, allow_plaintext: bool = False) -> Path:
        parsed = urllib.parse.urlsplit(url)
        scheme = parsed.scheme.lower()
        if scheme not in {"ftp", "ftps"} or not parsed.hostname:
            raise DownloadError("FTP URL must use ftp:// or ftps:// and include a host.")
        if scheme == "ftp" and not allow_plaintext:
            raise DownloadError("Plain FTP is unencrypted. Explicitly enable it to continue.")
        remote_path = urllib.parse.unquote(parsed.path)
        if not remote_path or remote_path.endswith("/"):
            raise DownloadError("FTP URL must identify a file.")
        directory = Path(directory).expanduser().resolve()
        directory.mkdir(parents=True, exist_ok=True)
        target = directory / safe_filename(filename or Path(remote_path).name)
        part = target.with_name(target.name + ".part")
        user = urllib.parse.unquote(parsed.username or "anonymous")
        password = urllib.parse.unquote(parsed.password or "anonymous@")
        client = (ftplib.FTP_TLS(context=ssl.create_default_context())
                  if scheme == "ftps" else ftplib.FTP())
        transferred = 0
        try:
            client.connect(parsed.hostname, parsed.port or 21, timeout=self.timeout)
            client.login(user, password)
            if scheme == "ftps":
                client.prot_p()
            try:
                total = client.size(remote_path)
            except ftplib.all_errors:
                total = None
            offset = part.stat().st_size if part.exists() else 0
            if total is not None and offset > total:
                part.unlink()
                offset = 0
            mode = "ab" if offset else "wb"
            with part.open(mode) as output:
                def write_chunk(chunk: bytes) -> None:
                    nonlocal transferred
                    output.write(chunk)
                    transferred += len(chunk)
                    if self.progress:
                        self.progress({"status": "downloading", "downloaded": offset + transferred,
                                       "total": total})
                try:
                    client.retrbinary(f"RETR {remote_path}", write_chunk,
                                      blocksize=256 * 1024, rest=offset if offset else None)
                except ftplib.error_perm:
                    if offset:
                        output.seek(0)
                        output.truncate()
                        transferred = 0
                        client.retrbinary(f"RETR {remote_path}", write_chunk,
                                          blocksize=256 * 1024)
                    else:
                        raise
            if total is not None and part.stat().st_size != total:
                raise DownloadError("FTP transfer size does not match the server.")
            part.replace(target)
        except BaseException:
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
