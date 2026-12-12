# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Headless command-line entry point."""
import argparse
from pathlib import Path
from ._meta import __app_name__, __version__
from .engine.downloader import HttpDownloader

def main() -> int:
    parser = argparse.ArgumentParser(prog="krb-downloader", description=__app_name__)
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_argument("url", nargs="?", help="Direct HTTP/HTTPS file URL")
    parser.add_argument("-o", "--output", type=Path, default=Path.cwd())
    parser.add_argument("-n", "--segments", type=int, default=8)
    args = parser.parse_args()
    if not args.url:
        parser.print_help()
        return 0
    def show(event: dict) -> None:
        if event.get("status") == "downloading":
            print(f"\r{event.get('downloaded', 0)} bytes | {event.get('speed', 0):.0f} B/s",
                  end="", flush=True)
    try:
        result = HttpDownloader(segments=args.segments, progress_callback=show).download(
            args.url, args.output)
        print(f"\nSaved: {result}")
        return 0
    except Exception as exc:
        parser.exit(1, f"Download failed: {exc}\n")

if __name__ == "__main__":
    raise SystemExit(main())
