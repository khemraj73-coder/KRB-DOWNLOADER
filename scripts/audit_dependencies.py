# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Inspect installed Python dependencies, licences and packaging boundaries."""
from __future__ import annotations

import argparse
from importlib import metadata
import json
from pathlib import Path
import re
import sys
from typing import Any

# Direct runtime dependencies by installation scope.
RUNTIME_CORE_DEPS: set[str] = set()
RUNTIME_GUI_ROOTS = {"customtkinter", "darkdetect", "packaging"}
BUILD_ROOTS = {"cx-freeze", "freeze-core", "wheel", "setuptools"}
LINUX_BUILD_ONLY_TOOLS = {"patchelf"}  # Pulled only by cx-Freeze on Linux, never installed/bundled on Windows.
WINDOWS_BUILD_ONLY_TOOLS = {"cabarchive", "lief", "python-msilib", "striprtf"}  # Pulled only by cx-Freeze/freeze-core on Windows, never bundled in Inno Setup installer.
DEV_ROOTS = {"pytest", "ruff", "iniconfig", "pluggy", "pygments"}
CI_AUDIT_ROOTS = {
    "pip-audit",
    "pip",
    "cachecontrol",
    "certifi",
    "charset-normalizer",
    "cyclonedx-python-lib",
    "defusedxml",
    "filelock",
    "idna",
    "license-expression",
    "markdown-it-py",
    "mdurl",
    "msgpack",
    "packageurl-python",
    "pip-api",
    "pip-requirements-parser",
    "py-serializable",
    "pyparsing",
    "requests",
    "rich",
    "sortedcontainers",
    "tomli",
    "tomli-w",
    "typing-extensions",
    "urllib3",
}
PROJECT_NAMES = {"krb-downloader"}

FORBIDDEN_BUNDLED_LICENCE_RE = re.compile(r"\b(?:A?L?GPL|LGPL)\b", re.IGNORECASE)
NON_BUNDLED_SCOPES = {"project", "ci-audit", "build-linux-only", "build-windows-only"}


def _normalise_name(name: str) -> str:
    return re.sub(r"[-_.]+", "-", name).lower()


def _extract_licence(meta: Any) -> str:
    expression = (meta.get("License-Expression") or "").strip()
    if expression:
        return expression
    raw = (meta.get("License") or "").strip()
    if raw and "\n" not in raw and len(raw) <= 80:
        return raw
    classifiers = [
        classifier.split("::")[-1].strip()
        for classifier in (meta.get_all("Classifier") or [])
        if classifier.startswith("License ::")
    ]
    return "; ".join(classifiers) if classifiers else "UNKNOWN"


def classify_package(name: str) -> str:
    normalised = _normalise_name(name)
    if normalised in PROJECT_NAMES:
        return "project"
    if normalised in RUNTIME_CORE_DEPS:
        return "runtime-core"
    if normalised in RUNTIME_GUI_ROOTS:
        return "runtime-gui"
    if normalised in BUILD_ROOTS:
        return "build"
    if normalised in LINUX_BUILD_ONLY_TOOLS and sys.platform != "win32":
        return "build-linux-only"
    if normalised in WINDOWS_BUILD_ONLY_TOOLS and sys.platform == "win32":
        return "build-windows-only"
    if normalised in DEV_ROOTS:
        return "dev"
    if normalised in CI_AUDIT_ROOTS:
        return "ci-audit"
    return "transitive"


def is_forbidden_bundled_licence(licence: str, scope: str) -> bool:
    """Return True if a package licence violates the no-GPL/LGPL bundle policy."""
    if scope in NON_BUNDLED_SCOPES:
        return False
    return bool(FORBIDDEN_BUNDLED_LICENCE_RE.search(licence))


def collect_inventory() -> dict[str, Any]:
    packages: list[dict[str, str]] = []
    forbidden: list[dict[str, str]] = []
    for dist in metadata.distributions():
        name = dist.metadata.get("Name") or ""
        if not name:
            continue
        version = dist.version or ""
        licence = _extract_licence(dist.metadata)
        scope = classify_package(name)
        entry = {
            "name": name,
            "version": version,
            "licence": licence,
            "scope": scope,
        }
        packages.append(entry)
        if is_forbidden_bundled_licence(licence, scope):
            forbidden.append(entry)
    packages.sort(key=lambda item: _normalise_name(item["name"]))
    forbidden.sort(key=lambda item: _normalise_name(item["name"]))
    return {
        "platform": sys.platform,
        "package_count": len(packages),
        "forbidden_bundled_licences": forbidden,
        "packages": packages,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Audit installed Python dependencies and licences.")
    parser.add_argument("--output", type=Path, help="Optional path to write JSON dependency inventory.")
    parser.add_argument(
        "--strict-licenses",
        action="store_true",
        help="Fail if any runtime, GUI, dev or Windows-build package has a GPL/LGPL/AGPL licence.",
    )
    args = parser.parse_args(argv)

    inventory = collect_inventory()
    if args.output is not None:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(inventory, indent=2) + "\n", encoding="utf-8")

    forbidden = inventory["forbidden_bundled_licences"]
    if args.strict_licenses and forbidden:
        print("Prohibited copyleft licence detected in bundled/runtime/dev/build packages:")
        for item in forbidden:
            print(f"  - {item['name']}=={item['version']} ({item['scope']}): {item['licence']}")
        return 1

    print(
        f"Audited {inventory['package_count']} installed packages on {inventory['platform']}; "
        f"{len(forbidden)} prohibited bundled copyleft finding(s)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
