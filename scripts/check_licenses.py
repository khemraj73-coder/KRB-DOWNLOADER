# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Check declared dependencies are noticed and listed licences are allowlisted."""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
PROJECT = (ROOT / "pyproject.toml").read_text(encoding="utf-8")
NOTICES = (ROOT / "THIRD_PARTY_NOTICES.md").read_text(encoding="utf-8")
ALLOWED = {"MIT", "BSD", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0", "PSF", "ISC", "OFL"}

dependencies = re.findall(r'"([A-Za-z0-9_.-]+(?:>=|==)[^"]+)"', PROJECT)
missing = [
    dependency for dependency in dependencies
    if dependency.split(">=")[0].split("==")[0].lower() not in NOTICES.lower()
]
licences = []
for line in NOTICES.splitlines():
    if line.startswith("|") and not line.startswith("|---") and "Component" not in line:
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if len(cells) >= 2:
            licences.append(cells[1])
unknown = sorted({licence for licence in licences if licence not in ALLOWED})
if missing or unknown:
    if missing:
        print("Dependencies missing from THIRD_PARTY_NOTICES.md:", ", ".join(missing))
    if unknown:
        print("Non-allowlisted licence labels:", ", ".join(unknown))
    sys.exit(1)
print("Declared dependency notice/licence labels passed. Review transitive and bundled licences manually.")
