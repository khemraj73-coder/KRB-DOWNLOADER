# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Headless command-line entry point."""
from __future__ import annotations

import argparse
from pathlib import Path
from urllib.parse import urlsplit

from ._meta import __app_name__, __version__
from .engine.downloader import HttpDownloader
from .protocols.ftp import FTPDownloader
from .protocols.hls import HLSDownloader


def main() -> int:
    parser = argparse.ArgumentParser(prog="krb-downloader", description=__app_name__)
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_argument("url", nargs="?", help="Direct file URL")
    parser.add_argument("-o", "--output", type=Path, default=Path.cwd())
    parser.add_argument("-n", "--segments", type=int, default=8,
                        help="HTTP segment count (1–32)")
    parser.add_argument("--protocol", choices=("auto", "http", "hls", "ftp", "ftps"),
                        default="auto", help="Choose HLS explicitly; auto detects FTP/FTPS")
    parser.add_argument("--allow-plain-ftp", action="store_true",
                        help="Explicitly allow unencrypted FTP (unsafe on untrusted networks)")
    parser.add_argument("--filename", help="Override the suggested output filename")
    parser.add_argument("--sha256", help="Expected SHA-256 digest for HTTP/HTTPS integrity checking")
    args = parser.parse_args()
    if not args.url:
        parser.print_help()
        return 0

    scheme = urlsplit(args.url).scheme.lower()
    protocol = args.protocol
    if protocol == "auto":
        protocol = {"ftp": "ftp", "ftps": "ftps"}.get(scheme, "http")
    if protocol == "http" and scheme not in {"http", "https"}:
        parser.error("--protocol http requires an HTTP or HTTPS URL")
    if protocol in {"ftp", "ftps"} and scheme != protocol:
        parser.error(f"--protocol {protocol} requires a {protocol}:// URL")
    if protocol == "hls" and scheme not in {"http", "https"}:
        parser.error("--protocol hls requires an HTTP or HTTPS playlist URL")
    if protocol == "ftp" and not args.allow_plain_ftp:
        parser.error("Plain FTP is unencrypted; pass --allow-plain-ftp only on a trusted network")
    if protocol != "http" and args.segments != 8:
        parser.error("--segments applies only to HTTP/HTTPS downloads")

    def show(event: dict) -> None:
        if event.get("status") == "downloading":
            total = event.get("total")
            total_text = f" / {total} bytes" if total is not None else ""
            print(f"\r{event.get('downloaded', 0)}{total_text} | "
                  f"{event.get('speed', 0):.0f} B/s", end="", flush=True)

    try:
        if protocol == "http":
            result = HttpDownloader(segments=args.segments, progress_callback=show).download(
                args.url, args.output, filename=args.filename, sha256=args.sha256)
        elif protocol in {"ftp", "ftps"}:
            result = FTPDownloader(progress=show).download(
                args.url, args.output, filename=args.filename,
                allow_plaintext=args.allow_plain_ftp)
        else:
            result = HLSDownloader(progress=show).download(
                args.url, args.output, filename=args.filename)
        print(f"\nSaved: {result}")
        return 0
    except Exception as exc:
        parser.exit(1, f"Download failed: {exc}\n")


if __name__ == "__main__":
    raise SystemExit(main())
