# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Basic declared-dependency notice gate; transitive licences need release review."""
from pathlib import Path
import re
import sys

root = Path(__file__).resolve().parents[1]
project = (root / "pyproject.toml").read_text(encoding="utf-8")
notices = (root / "THIRD_PARTY_NOTICES.md").read_text(encoding="utf-8").lower()
deps = re.findall(r'"([A-Za-z0-9_.-]+(?:>=|==)[^"]+)"', project)
missing = [dep for dep in deps if dep.split(">=")[0].split("==")[0].lower() not in notices]
if missing:
    print("Missing third-party notices:", ", ".join(missing))
    sys.exit(1)
print("Declared dependency notice check passed; inspect transitive and bundled licences manually.")
