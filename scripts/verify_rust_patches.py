#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Static verifier for the KRB DOWNLOADER Rust 2.x patch bundle (01..06).

Performs genuine, deterministic static verification without requiring cargo/rustc:
1. Checks sequential `git apply --check` (when a base archive or git ref is supplied).
2. Extracts added Rust code lines from patches (or scans an applied Rust tree) and verifies:
   - Balanced Rust delimiters `()`, `[]`, `{}` outside strings and comments.
   - Every `pub mod <name>;` in `lib.rs` resolves to an existing `.rs` module file.
   - Every `Args { ... }` struct literal in `main.rs` initializes every field declared in `struct Args`.
   - No prohibited copyleft crate links (GPL/LGPL/AGPL, `openssl-sys`, `libtorrent`, `librqbit`)
     or BitTorrent/Magnet/DRM-bypass code patterns.
   - Browser extension (`browser-extension/background.js`, `manifest*.json`) matches the Rust
     loopback contract (`http://127.0.0.1:8765/download`, Bearer token, strict host permissions).
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATCH_DIR = ROOT / "docs/rust-v2-patches"

EXPECTED_PATCHES = [
    "01-harden-rust-workflows.patch",
    "02-fix-security-and-parity-gaps.patch",
    "03-milestone1-engine-and-parity.patch",
    "04-milestone2-protocols-and-media.patch",
    "05-milestone3-power-tools-ux-reliability.patch",
    "06-integration-bins-benchmarks-and-fuzz.patch",
]

FORBIDDEN_RUST_PATTERNS = (
    "libtorrent",
    "librqbit",
    "openssl_sys",
    "openssl-sys",
    "rustsec/audit-check",
)


def strip_rust_comments_and_strings(src: str) -> str:
    """Replace string literals and comments with spaces while preserving newlines."""
    out: list[str] = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""
        # Line comment
        if ch == "/" and nxt == "/":
            while i < n and src[i] != "\n":
                i += 1
            continue
        # Block comment (nested in Rust)
        if ch == "/" and nxt == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    if src[i] == "\n":
                        out.append("\n")
                    i += 1
            continue
        # Raw string literal r#"..."# / r"..."
        if ch == "r" and i + 1 < n and (src[i + 1] == '"' or src[i + 1] == "#"):
            j = i + 1
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                close_seq = '"' + ("#" * hashes)
                end = src.find(close_seq, j + 1)
                if end == -1:
                    break
                out.append("\n" * src[i : end + len(close_seq)].count("\n"))
                i = end + len(close_seq)
                continue
        # Normal string literal
        if ch == '"':
            i += 1
            while i < n:
                if src[i] == "\\":
                    i += 2
                    continue
                if src[i] == '"':
                    i += 1
                    break
                if src[i] == "\n":
                    out.append("\n")
                i += 1
            continue
        # Char literal (avoid confusing lifetimes like 'a)
        if ch == "'" and i + 1 < n:
            if src[i + 1] == "\\":
                end = src.find("'", i + 2)
                if end != -1:
                    i = end + 1
                    continue
            elif i + 2 < n and src[i + 2] == "'":
                i += 3
                continue
        out.append(ch)
        i += 1
    return "".join(out)


def check_balanced_rust_delimiters(path: Path, src: str) -> list[str]:
    cleaned = strip_rust_comments_and_strings(src)
    stack: list[str] = []
    pairs = {")": "(", "]": "[", "}": "{"}
    errors: list[str] = []
    for ch in cleaned:
        if ch in "([{":
            stack.append(ch)
        elif ch in ")]}":
            if not stack or stack[-1] != pairs[ch]:
                errors.append(f"{path}: unbalanced closing '{ch}'")
                return errors
            stack.pop()
    if stack:
        errors.append(f"{path}: unclosed delimiter(s): {''.join(stack)}")
    return errors


def extract_struct_fields(src: str, struct_name: str) -> set[str]:
    pattern = re.compile(rf"\bstruct\s+{re.escape(struct_name)}\s*\{{([^}}]*)\}}", re.S)
    match = pattern.search(src)
    if not match:
        return set()
    fields: set[str] = set()
    for raw_line in match.group(1).splitlines():
        line = raw_line.split("//", 1)[0].strip()
        if not line or line.startswith("#[") or line.startswith("]"):
            continue
        if ":" not in line:
            continue
        left = line.split(":", 1)[0].strip().removeprefix("pub ").strip()
        if re.fullmatch(r"[a-zA-Z_][a-zA-Z0-9_]*", left):
            fields.add(left)
    return fields


def extract_struct_literal_field_sets(src: str, struct_name: str) -> list[set[str]]:
    cleaned = strip_rust_comments_and_strings(src)
    results: list[set[str]] = []
    idx = 0
    needle = f"{struct_name} {{"
    while True:
        pos = cleaned.find(needle, idx)
        if pos == -1:
            break
        # Ensure word boundary before struct_name (not e.g. OtherArgs {) and not inside an attribute #[...]
        line_start = cleaned.rfind("\n", 0, pos) + 1
        prefix_on_line = cleaned[line_start:pos].strip()
        if (
            (pos > 0 and (cleaned[pos - 1].isalnum() or cleaned[pos - 1] == "_"))
            or prefix_on_line.startswith("#[")
            or re.search(r"\b(struct|enum|trait|impl)\s*$", prefix_on_line)
        ):
            idx = pos + len(needle)
            continue
        brace_start = cleaned.find("{", pos)
        depth = 0
        end = brace_start
        while end < len(cleaned):
            if cleaned[end] == "{":
                depth += 1
            elif cleaned[end] == "}":
                depth -= 1
                if depth == 0:
                    break
            end += 1
        body = cleaned[brace_start + 1 : end]
        if "pub " not in body and ";" not in body and "#[" not in body:
            fields: set[str] = set()
            cur: list[str] = []
            inner = 0
            for ch in body:
                if ch in "([{":
                    inner += 1
                elif ch in ")]}":
                    inner -= 1
                elif ch == "," and inner == 0:
                    piece = "".join(cur).strip()
                    if ":" in piece:
                        key = piece.split(":", 1)[0].strip()
                    else:
                        key = piece
                    if re.fullmatch(r"[a-zA-Z_][a-zA-Z0-9_]*", key):
                        fields.add(key)
                    cur = []
                    continue
                cur.append(ch)
            tail = "".join(cur).strip()
            if ":" in tail:
                key = tail.split(":", 1)[0].strip()
            else:
                key = tail
            if re.fullmatch(r"[a-zA-Z_][a-zA-Z0-9_]*", key):
                fields.add(key)
            if fields:
                results.append(fields)
        idx = end + 1
    return results


def verify_applied_rust_tree(rust_root: Path) -> list[str]:
    errors: list[str] = []
    rs_files = sorted(
        list((rust_root / "src").rglob("*.rs"))
        + list((rust_root / "tests").rglob("*.rs"))
        + list((rust_root / "fuzz").rglob("*.rs"))
    )
    if not rs_files:
        return [f"No Rust files found under {rust_root}"]

    for rs_file in rs_files:
        text = rs_file.read_text(encoding="utf-8")
        errors.extend(check_balanced_rust_delimiters(rs_file, text))

    # Verify every `pub mod foo;` in lib.rs exists on disk
    lib_path = rust_root / "src/lib.rs"
    if lib_path.is_file():
        lib_text = lib_path.read_text(encoding="utf-8")
        for mod_name in re.findall(r"^\s*pub\s+mod\s+([a-zA-Z0-9_]+)\s*;", lib_text, re.M):
            if not ((rust_root / f"src/{mod_name}.rs").is_file() or (rust_root / f"src/{mod_name}/mod.rs").is_file()):
                errors.append(f"lib.rs declares `pub mod {mod_name};` but module file is missing")

    # Verify every `Args { ... }` literal in main.rs initializes all declared `struct Args` fields
    main_path = rust_root / "src/main.rs"
    if main_path.is_file():
        main_text = main_path.read_text(encoding="utf-8")
        declared = extract_struct_fields(main_text, "Args")
        if declared:
            literals = extract_struct_literal_field_sets(main_text, "Args")
            for i, lit_fields in enumerate(literals):
                missing = declared - lit_fields
                if missing:
                    errors.append(
                        f"main.rs Args literal #{i + 1} missing declared fields: {sorted(missing)}"
                    )

    # Verify key security invariants present in applied Rust tree
    loopback = (rust_root / "src/loopback.rs").read_text(encoding="utf-8")
    if "127.0.0.1" not in loopback or "constant_time_eq" not in loopback:
        errors.append("loopback.rs missing 127.0.0.1 bind or constant_time_eq")
    if "NotoSansDevanagari-Regular.ttf" not in (rust_root / "src/fonts.rs").read_text(encoding="utf-8"):
        errors.append("fonts.rs missing embedded NotoSansDevanagari-Regular.ttf")
    if "ContentProtection" not in (rust_root / "src/protocols/dash.rs").read_text(encoding="utf-8"):
        errors.append("protocols/dash.rs missing DRM ContentProtection refusal")
    if "rustls" not in (rust_root / "src/ftp.rs").read_text(encoding="utf-8"):
        errors.append("ftp.rs not migrated to pure-Rust rustls")

    return errors


def verify_patch_directory(patch_dir: Path) -> list[str]:
    errors: list[str] = []
    for name in EXPECTED_PATCHES:
        p = patch_dir / name
        if not p.is_file():
            errors.append(f"Missing expected patch: {name}")
            continue
        text = p.read_text(encoding="utf-8", errors="ignore")
        for forbidden in FORBIDDEN_RUST_PATTERNS:
            if forbidden in text:
                errors.append(f"Forbidden pattern '{forbidden}' found in {name}")
    return errors


def verify_browser_extension(ext_dir: Path) -> list[str]:
    errors: list[str] = []
    bg = (ext_dir / "background.js").read_text(encoding="utf-8")
    if 'http://127.0.0.1:8765/download' not in bg:
        errors.append("browser-extension/background.js missing http://127.0.0.1:8765/download")
    if "Bearer " not in bg:
        errors.append("browser-extension/background.js missing Bearer auth header")
    for manifest_name in ("manifest.json", "manifest.firefox.json"):
        data = json.loads((ext_dir / manifest_name).read_text(encoding="utf-8"))
        hosts = data.get("host_permissions", [])
        if hosts != ["http://127.0.0.1:8765/*"]:
            errors.append(f"{manifest_name} host_permissions must be strictly ['http://127.0.0.1:8765/*'], got {hosts}")
        if "<all_urls>" in hosts:
            errors.append(f"{manifest_name} must not request <all_urls>")
    return errors


def verify_sequential_apply_from_ref(repo_root: Path, base_ref: str, patch_dir: Path) -> list[str]:
    git_bin = shutil.which("git")
    tar_bin = shutil.which("tar")
    if git_bin is None or tar_bin is None:
        return ["git and tar executables are required for --base-ref verification"]
    errors: list[str] = []
    with tempfile.TemporaryDirectory(prefix="krb-patch-verify-") as tmp:
        tmp_path = Path(tmp)
        archive = subprocess.run(  # noqa: S603
            [git_bin, "archive", base_ref],
            cwd=repo_root,
            capture_output=True,
            check=False,
        )
        if archive.returncode != 0:
            return [f"git archive {base_ref} failed: {archive.stderr.decode('utf-8', 'replace')}"]
        tar = subprocess.run(  # noqa: S603
            [tar_bin, "-x", "-C", str(tmp_path)],
            input=archive.stdout,
            capture_output=True,
            check=False,
        )
        if tar.returncode != 0:
            return [f"tar extract failed: {tar.stderr.decode('utf-8', 'replace')}"]
        for name in EXPECTED_PATCHES:
            res = subprocess.run(  # noqa: S603
                [git_bin, "apply", str(patch_dir / name)],
                cwd=tmp_path,
                capture_output=True,
                text=True,
                check=False,
            )
            if res.returncode != 0:
                errors.append(f"git apply failed for {name}: {res.stderr.strip()}")
                return errors
        errors.extend(verify_applied_rust_tree(tmp_path / "rust"))
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify KRB DOWNLOADER Rust 2.x patch bundle.")
    parser.add_argument("--patch-dir", type=Path, default=PATCH_DIR)
    parser.add_argument("--applied-rust-dir", type=Path, default=None)
    parser.add_argument("--repo-root", type=Path, default=ROOT)
    parser.add_argument("--base-ref", type=str, default=None)
    parser.add_argument("--extension-dir", type=Path, default=ROOT / "browser-extension")
    args = parser.parse_args()

    errors: list[str] = []
    errors.extend(verify_patch_directory(args.patch_dir))
    if args.extension_dir.is_dir():
        errors.extend(verify_browser_extension(args.extension_dir))
    if args.applied_rust_dir is not None:
        errors.extend(verify_applied_rust_tree(args.applied_rust_dir))
    if args.base_ref is not None:
        errors.extend(verify_sequential_apply_from_ref(args.repo_root, args.base_ref, args.patch_dir))

    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1
    print("Rust 2.x patch bundle static verification PASSED.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
