# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Validate repository-local Markdown links and release citation metadata."""
from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
LINK_RE = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)")
VERSION_RE = re.compile(r'^__version__\s*=\s*["\']([^"\']+)["\']', re.MULTILINE)
CFF_VERSION_RE = re.compile(r'^version:\s*["\']?([^"\'\s]+)', re.MULTILINE)


def markdown_files() -> list[Path]:
    return sorted(
        path for path in ROOT.rglob("*.md")
        if not any(part in {".git", ".venv", "build", "dist", "node_modules", "target"} for part in path.parts)
    )


def check_links() -> list[str]:
    errors: list[str] = []
    for source in markdown_files():
        content = source.read_text(encoding="utf-8")
        for raw_target in LINK_RE.findall(content):
            target = raw_target.strip("<>")
            parsed = urlsplit(target)
            if parsed.scheme or parsed.netloc or not parsed.path:
                continue
            relative = unquote(parsed.path)
            destination = (source.parent / relative).resolve()
            try:
                destination.relative_to(ROOT.resolve())
            except ValueError:
                errors.append(f"{source.relative_to(ROOT)}: link escapes repository: {target}")
                continue
            if not destination.exists():
                errors.append(f"{source.relative_to(ROOT)}: missing link target: {target}")
    return errors


def check_release_metadata() -> list[str]:
    errors: list[str] = []
    meta = (ROOT / "src/krb_downloader/_meta.py").read_text(encoding="utf-8")
    citation = (ROOT / "CITATION.cff").read_text(encoding="utf-8")
    app_match = VERSION_RE.search(meta)
    cff_match = CFF_VERSION_RE.search(citation)
    if not app_match or not cff_match:
        return ["Could not read application/CITATION.cff version metadata."]
    if app_match.group(1) != cff_match.group(1):
        errors.append(
            f"CITATION.cff version {cff_match.group(1)} does not match app version {app_match.group(1)}."
        )
    return errors


def main() -> int:
    errors = check_links() + check_release_metadata()
    if errors:
        print("\n".join(errors))
        return 1
    print(f"Documentation links and citation metadata passed ({len(markdown_files())} Markdown files).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
