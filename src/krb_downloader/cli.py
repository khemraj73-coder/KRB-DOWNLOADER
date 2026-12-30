# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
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
    parser.add_argument("--conflict", choices=("rename", "overwrite", "skip"), default="rename",
                        help="How to handle an existing destination file")
    parser.add_argument("--sha256", help="Expected SHA-256 digest for HTTP/HTTPS integrity checking")
    parser.add_argument("--header", action="append", default=[],
                        help="Add an HTTP header as 'Name: Value' (repeatable; not saved)")
    parser.add_argument("--proxy", help="Use an HTTP/HTTPS proxy for direct HTTP downloads")
    args = parser.parse_args()
    if not args.url:
        parser.print_help()
        return 0

    try:
        parsed_url = urlsplit(args.url)
        _port = parsed_url.port
    except ValueError:
        parser.error("Invalid URL")
    scheme = parsed_url.scheme.lower()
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
    if protocol != "http" and (args.sha256 or args.header or args.proxy):
        parser.error("--sha256, --header and --proxy apply only to HTTP/HTTPS")
    headers = {}
    reserved_headers = {"host", "range", "if-range", "content-length", "transfer-encoding"}
    for value in args.header:
        name, separator, header_value = value.partition(":")
        name = name.strip()
        if (not separator or not name or name.lower() in reserved_headers
                or "\r" in header_value or "\n" in header_value):
            parser.error("Invalid or reserved --header value")
        headers[name] = header_value.strip()
    proxies = None
    if args.proxy:
        try:
            proxy_url = urlsplit(args.proxy)
            _proxy_port = proxy_url.port
        except ValueError:
            parser.error("Invalid proxy URL")
        if (proxy_url.scheme not in {"http", "https"} or not proxy_url.hostname
                or proxy_url.username is not None or proxy_url.password is not None):
            parser.error("--proxy must be an HTTP/HTTPS URL without embedded credentials")
        proxies = {"http": args.proxy, "https": args.proxy}

    def show(event: dict) -> None:
        if event.get("status") == "downloading":
            total = event.get("total")
            total_text = f" / {total} bytes" if total is not None else ""
            speed = event.get("speed")
            speed_text = f" | {speed:.0f} B/s" if speed is not None else ""
            print(f"\r{event.get('downloaded', 0)}{total_text}{speed_text}",
                  end="", flush=True)

    try:
        if protocol == "http":
            result = HttpDownloader(
                segments=args.segments, progress_callback=show, proxies=proxies
            ).download(
                args.url, args.output, filename=args.filename, sha256=args.sha256,
                headers=headers, conflict=args.conflict,
            )
        elif protocol in {"ftp", "ftps"}:
            result = FTPDownloader(progress=show).download(
                args.url, args.output, filename=args.filename,
                allow_plaintext=args.allow_plain_ftp, conflict=args.conflict)
        else:
            result = HLSDownloader(progress=show).download(
                args.url, args.output, filename=args.filename, conflict=args.conflict)
        print(f"\nSaved: {result}")
        return 0
    except Exception as exc:
        parser.exit(1, f"Download failed: {exc}\n")


if __name__ == "__main__":
    raise SystemExit(main())
