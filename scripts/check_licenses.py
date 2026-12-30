# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Check declared dependencies are noticed and listed licences are allowlisted."""
from __future__ import annotations

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
PROJECT = (ROOT / "pyproject.toml").read_text(encoding="utf-8")
NOTICES = (ROOT / "THIRD_PARTY_NOTICES.md").read_text(encoding="utf-8")
ALLOWED = {
    "MIT",
    "BSD",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Apache-2.0",
    "Apache-2.0 OR BSD-2-Clause",
    "PSF",
    "ISC",
    "OFL",
    "CC0-1.0",
    "MIT OR Apache-2.0",
    "OFL-1.1",
    "blessing",
    "ISC AND MIT",
}
FORBIDDEN_TOKENS = ("GPL", "LGPL", "AGPL")


def check_notices(project_text: str = PROJECT, notices_text: str = NOTICES) -> list[str]:
    errors: list[str] = []
    dependencies = re.findall(r'"([A-Za-z0-9_.-]+(?:>=|==)[^"]+)"', project_text)
    if not dependencies:
        errors.append("No declared dependencies found in pyproject.toml.")
    notices_lower = notices_text.lower()
    missing = [
        dependency for dependency in dependencies
        if dependency.split(">=")[0].split("==")[0].lower() not in notices_lower
    ]
    if missing:
        errors.append("Dependencies missing from THIRD_PARTY_NOTICES.md: " + ", ".join(missing))

    licences: list[str] = []
    for line in notices_text.splitlines():
        if line.startswith("|") and not line.startswith("|---") and "Component" not in line:
            cells = [cell.strip() for cell in line.strip("|").split("|")]
            if len(cells) >= 2 and cells[0] and cells[1]:
                licences.append(cells[1])
    if not licences:
        errors.append("No licence table entries found in THIRD_PARTY_NOTICES.md.")

    forbidden = sorted({
        licence for licence in licences
        if any(token in licence.upper() for token in FORBIDDEN_TOKENS)
    })
    if forbidden:
        errors.append("Prohibited copyleft licence labels found: " + ", ".join(forbidden))

    unknown = sorted({licence for licence in licences if licence not in ALLOWED})
    if unknown:
        errors.append("Non-allowlisted licence labels: " + ", ".join(unknown))
    return errors


def main() -> int:
    errors = check_notices()
    if errors:
        for error in errors:
            print(error)
        return 1
    print("Declared dependency notice/licence labels passed. Review transitive and bundled licences manually.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
