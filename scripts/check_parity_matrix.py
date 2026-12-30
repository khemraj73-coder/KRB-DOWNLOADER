# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Verify that every Python 0.2.0 CLI flag, setting key, SQLite column, locale, and extension manifest is mapped in docs/RUST_PARITY_MATRIX.md."""
from __future__ import annotations

import ast
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC_ROOT = ROOT / "src/krb_downloader"
EXT_DIR = ROOT / "browser-extension"
MATRIX_PATH = ROOT / "docs/RUST_PARITY_MATRIX.md"


def _extract_python_cli_flags(cli_path: Path) -> set[str]:
    tree = ast.parse(cli_path.read_text(encoding="utf-8"))
    flags: set[str] = set()
    for node in ast.walk(tree):
        if (
            isinstance(node, ast.Call)
            and isinstance(node.func, ast.Attribute)
            and node.func.attr == "add_argument"
        ):
            for arg in node.args:
                if isinstance(arg, ast.Constant) and isinstance(arg.value, str):
                    flags.add(arg.value)
    return flags


def _extract_python_settings_and_columns(storage_path: Path) -> tuple[set[str], set[str]]:
    src = storage_path.read_text(encoding="utf-8")
    tree = ast.parse(src)
    settings_keys: set[str] = set()
    for node in tree.body:
        if (
            isinstance(node, ast.AnnAssign)
            and isinstance(node.target, ast.Name)
            and node.target.id == "DEFAULT_SETTINGS"
            and isinstance(node.value, ast.Dict)
        ):
            for key in node.value.keys:
                if isinstance(key, ast.Constant) and isinstance(key.value, str):
                    settings_keys.add(key.value)
    # Extract CREATE TABLE downloads (...) columns
    m = re.search(r"CREATE TABLE IF NOT EXISTS downloads\s*\((.*?)\)\s*\"\"\"", src, re.S)
    columns: set[str] = set()
    if m:
        for line in m.group(1).splitlines():
            line = line.strip().rstrip(",")
            if not line or line.upper().startswith(("PRIMARY KEY", "FOREIGN KEY", "CHECK")):
                continue
            col = line.split()[0]
            if re.fullmatch(r"[a-z_]+", col):
                columns.add(col)
    return settings_keys, columns


def check_parity_matrix(
    repo_root: Path = ROOT,
    matrix_path: Path = MATRIX_PATH,
) -> list[str]:
    errors: list[str] = []
    if not matrix_path.is_file():
        return [f"Missing parity matrix document: {matrix_path}"]

    matrix_text = matrix_path.read_text(encoding="utf-8")
    src_root = repo_root / "src/krb_downloader"
    ext_dir = repo_root / "browser-extension"

    # 1. Every Python CLI argument must appear in the parity matrix
    cli_flags = _extract_python_cli_flags(src_root / "cli.py")
    missing_flags = sorted(f for f in cli_flags if f not in matrix_text)
    if missing_flags:
        errors.append(f"Parity matrix missing Python CLI flags: {missing_flags}")

    # 2. Every Python DEFAULT_SETTINGS key must appear in the parity matrix
    settings_keys, sql_columns = _extract_python_settings_and_columns(src_root / "engine/storage.py")
    missing_settings = sorted(k for k in settings_keys if f"`{k}`" not in matrix_text)
    if missing_settings:
        errors.append(f"Parity matrix missing Python DEFAULT_SETTINGS keys: {missing_settings}")

    # 3. Every Python downloads SQLite column must appear in the parity matrix
    missing_cols = sorted(c for c in sql_columns if f"`{c}`" not in matrix_text)
    if missing_cols:
        errors.append(f"Parity matrix missing Python SQLite downloads columns: {missing_cols}")

    # 4. Every locale file (en, ne, hi) and theme file (dark, light) must be referenced
    for loc in ("en", "ne", "hi"):
        if loc not in matrix_text:
            errors.append(f"Parity matrix missing locale '{loc}'")
        if not (src_root / "locales" / f"{loc}.json").is_file():
            errors.append(f"Missing locale file locales/{loc}.json")
    for theme in ("dark", "light"):
        if not (src_root / "themes" / f"{theme}.json").is_file():
            errors.append(f"Missing theme file themes/{theme}.json")

    # 5. Browser extension manifests & host permission must be referenced and minimal
    for manifest in ("manifest.json", "manifest.firefox.json"):
        if manifest not in matrix_text:
            errors.append(f"Parity matrix missing browser extension manifest '{manifest}'")
        data = json.loads((ext_dir / manifest).read_text(encoding="utf-8"))
        if data.get("host_permissions") != ["http://127.0.0.1:8765/*"]:
            errors.append(f"{manifest} host_permissions changed unexpectedly: {data.get('host_permissions')}")

    # 6. Explicit non-goals must be documented
    for required_phrase in ("BitTorrent", "GPL/LGPL/AGPL", "UNVERIFIED"):
        if required_phrase not in matrix_text:
            errors.append(f"Parity matrix missing required boundary disclosure '{required_phrase}'")

    return errors


def main() -> int:
    errors = check_parity_matrix()
    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1
    print("Python-to-Rust feature parity matrix verified against src/krb_downloader and browser-extension.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
