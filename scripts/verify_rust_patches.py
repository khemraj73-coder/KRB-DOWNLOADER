#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Static verifier for the KRB DOWNLOADER Rust 2.x patch bundle (01..09).

Performs genuine, deterministic static verification without requiring cargo/rustc:
1. Checks sequential `git apply` (when a base archive or git ref is supplied).
2. Extracts added Rust code lines from patches (or scans an applied Rust tree) and verifies:
   - Balanced Rust delimiters `()`, `[]`, `{}` outside strings and comments.
   - MSRV 1.85.1 compatibility: rejects Rust 1.88+ `if let ... && ...` let-chains (E0658).
   - Module graph & cross-module symbol resolution (`pub mod` declarations, `use crate::...`
     / `use krb_downloader::...` imports, and `Type::method` / `module::fn` calls).
   - Every `Args { ... }` struct literal in `main.rs` initializes every field declared in `struct Args`.
   - Cargo manifests (`Cargo.toml`, `fuzz/Cargo.toml`) & `deny.toml`: zero copyleft / OpenSSL /
     C libdbus / aws-lc-sys deps, required direct deps present, `tokio` `sync` feature,
     `suppaftp` `rustls-ring` (not `native-tls`), `windows-sys` `Win32_Security_Cryptography`,
     valid `deny.toml` without fabricated license-file hashes, and fuzz targets exercising `krb_downloader`.
   - Security & parity invariants (`verify_strict` Ed25519, `BCryptGenRandom`, DASH `dynamic`
     default, FTP embedded password refusal, bundled OFL Devanagari font, all 4 Windows binaries).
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
import tomllib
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
    "07-compile-security-msrv-and-parity-fixes.patch",
    "08-rust-ci-verification-and-benchmark-gate.patch",
    "09-sync-workflows-and-rust-ci-hardening.patch",
]

FORBIDDEN_RUST_PATTERNS = (
    "libtorrent",
    "librqbit",
    "openssl_sys",
    "openssl-sys",
    "rustsec/audit-check",
)

FORBIDDEN_CRATES = {
    "openssl",
    "openssl-sys",
    "native-tls",
    "libtorrent-sys",
    "librqbit",
    "aws-lc-rs",
    "aws-lc-sys",
    "gtk-sys",
    "appindicator",
    "libdbus-sys",
    "dbus",
}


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
                if ch_next := src[i]:
                    if ch_next == '"':
                        i += 1
                        break
                    if ch_next == "\n":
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


def find_msrv_let_chains(path: Path, src: str) -> list[str]:
    """Detect Rust 1.88+ let-chains (`if let ... && ...`) that fail on MSRV 1.85.1 (E0658)."""
    cleaned = strip_rust_comments_and_strings(src)
    lines = cleaned.splitlines()
    errors: list[str] = []
    for i, line in enumerate(lines):
        if re.search(r"\bif\s+let\b.+&&", line) or (
            re.search(r"\bif\s+let\b", line)
            and i + 1 < len(lines)
            and re.match(r"^\s*&&", lines[i + 1])
        ):
            errors.append(
                f"{path}:{i + 1}: Rust 1.88+ let-chain (`if let ... && ...`) breaks MSRV 1.85.1 (E0658)"
            )
    return errors


def _strip_cfg_test_mods(cleaned: str) -> str:
    """Remove `mod tests { ... }` blocks by brace matching without dropping later production code."""
    out: list[str] = []
    i = 0
    n = len(cleaned)
    pattern = re.compile(r"\bmod\s+tests\s*\{")
    while i < n:
        m = pattern.search(cleaned, i)
        if not m:
            out.append(cleaned[i:])
            break
        out.append(cleaned[i : m.start()])
        start = m.end() - 1
        depth = 0
        end = start
        while end < n:
            if cleaned[end] == "{":
                depth += 1
            elif cleaned[end] == "}":
                depth -= 1
                if depth == 0:
                    end += 1
                    break
            end += 1
        out.append("\n" * cleaned[start:end].count("\n"))
        i = end
    return "".join(out)


def extract_module_symbols(src: str) -> tuple[set[str], dict[str, set[str]]]:
    """Extract top-level `pub` symbols and `Type::method` (including derived & trait impls) from Rust source."""
    cleaned = strip_rust_comments_and_strings(src)
    production = _strip_cfg_test_mods(cleaned)
    pub_symbols: set[str] = set()
    for m in re.finditer(
        r"^\s*pub(?:\([^)]*\))?\s+(?:async\s+)?(?:fn|struct|enum|trait|type|const|static|mod|use)\s+([A-Za-z_][A-Za-z0-9_]*)",
        production,
        re.M,
    ):
        pub_symbols.add(m.group(1))
    assoc_methods: dict[str, set[str]] = {}
    # Handle `#[derive(..., Default, ...)] pub struct/enum Foo`
    for dm in re.finditer(
        r"#\[derive\([^\]]*\)\]\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum)\s+([A-Za-z_][A-Za-z0-9_]*)",
        production,
        re.S,
    ):
        derive_block, type_name = dm.group(0), dm.group(1)
        if re.search(r"\bDefault\b", derive_block):
            assoc_methods.setdefault(type_name, set()).add("default")
        if re.search(r"\bFromStr\b", derive_block):
            assoc_methods.setdefault(type_name, set()).add("from_str")
    # Inherent impls: `impl Type { ... }`
    for impl_match in re.finditer(
        r"\bimpl(?:\s*<[^>]*>)?\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{",
        production,
    ):
        type_name = impl_match.group(1)
        start = impl_match.end() - 1
        depth = 0
        end = start
        while end < len(production):
            if production[end] == "{":
                depth += 1
            elif production[end] == "}":
                depth -= 1
                if depth == 0:
                    break
            end += 1
        body = production[start + 1 : end]
        for fm in re.finditer(r"\bpub(?:\([^)]*\))?\s+(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", body):
            assoc_methods.setdefault(type_name, set()).add(fm.group(1))
            pub_symbols.add(fm.group(1))
    # Trait impls: `impl ... Trait for Type { ... }` (covers `Default::default`, `From::from`, etc.)
    for trait_match in re.finditer(
        r"\bimpl(?:\s*<[^>]*>)?\s+([A-Za-z_][A-Za-z0-9_]*)(?:::[A-Za-z_][A-Za-z0-9_]*)*\s+for\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{",
        production,
    ):
        trait_name, type_name = trait_match.group(1), trait_match.group(2)
        if trait_name == "Default":
            assoc_methods.setdefault(type_name, set()).add("default")
        elif trait_name == "FromStr":
            assoc_methods.setdefault(type_name, set()).add("from_str")
        start = trait_match.end() - 1
        depth = 0
        end = start
        while end < len(production):
            if production[end] == "{":
                depth += 1
            elif production[end] == "}":
                depth -= 1
                if depth == 0:
                    break
            end += 1
        body = production[start + 1 : end]
        for fm in re.finditer(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", body):
            assoc_methods.setdefault(type_name, set()).add(fm.group(1))
    return pub_symbols, assoc_methods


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
                    key = piece.split(":", 1)[0].strip() if ":" in piece else piece
                    if re.fullmatch(r"[a-zA-Z_][a-zA-Z0-9_]*", key):
                        fields.add(key)
                    cur = []
                    continue
                cur.append(ch)
            tail = "".join(cur).strip()
            key = tail.split(":", 1)[0].strip() if ":" in tail else tail
            if re.fullmatch(r"[a-zA-Z_][a-zA-Z0-9_]*", key):
                fields.add(key)
            if fields:
                results.append(fields)
        idx = end + 1
    return results


def _parse_use_tree(prefix: str, tree: str) -> list[tuple[str, ...]]:
    """Parse a Rust `use` suffix (including `{a, b::{c, d}}`) into symbol paths."""
    items: list[tuple[str, ...]] = []
    tree = tree.strip()
    if tree.startswith("::"):
        tree = tree[2:].strip()
    prefix_parts = tuple(p for p in prefix.split("::") if p)
    if "{" not in tree:
        sym = tree.split(" as ", 1)[0].strip()
        if sym:
            items.append(prefix_parts + tuple(p.strip() for p in sym.split("::") if p.strip()))
        return items
    brace_idx = tree.index("{")
    head = tree[:brace_idx].strip().rstrip(":")
    rest = tree[brace_idx + 1 :]
    # find matching closing brace
    depth = 1
    end = 0
    while end < len(rest) and depth > 0:
        if rest[end] == "{":
            depth += 1
        elif rest[end] == "}":
            depth -= 1
        end += 1
    inside = rest[: end - 1]
    next_prefix = "::".join(p for p in (*prefix_parts, head) if p)
    # split top-level commas inside brace
    parts: list[str] = []
    buf: list[str] = []
    d = 0
    for ch in inside:
        if ch == "{":
            d += 1
        elif ch == "}":
            d -= 1
        elif ch == "," and d == 0:
            parts.append("".join(buf))
            buf = []
            continue
        buf.append(ch)
    if "".join(buf).strip():
        parts.append("".join(buf))
    for part in parts:
        items.extend(_parse_use_tree(next_prefix, part))
    return items


def verify_cross_module_symbols(rust_root: Path, rs_files: list[Path]) -> list[str]:
    """Verify `pub mod` declarations and cross-module `use crate::...` / `krb_downloader::...` symbols."""
    errors: list[str] = []
    src_root = rust_root / "src"
    lib_path = src_root / "lib.rs"
    if not lib_path.is_file():
        return errors

    module_text: dict[tuple[str, ...], str] = {}
    module_symbols: dict[tuple[str, ...], set[str]] = {}
    module_assoc: dict[tuple[str, ...], dict[str, set[str]]] = {}

    def load_module(mod_path: tuple[str, ...]) -> None:
        if mod_path in module_text:
            return
        if len(mod_path) == 1:
            cand = src_root / f"{mod_path[0]}.rs"
            if not cand.is_file():
                cand = src_root / mod_path[0] / "mod.rs"
        else:
            cand = src_root.joinpath(*mod_path[:-1], f"{mod_path[-1]}.rs")
            if not cand.is_file():
                cand = src_root.joinpath(*mod_path, "mod.rs")
        if not cand.is_file():
            return
        text = cand.read_text(encoding="utf-8")
        module_text[mod_path] = text
        syms, assoc = extract_module_symbols(text)
        module_symbols[mod_path] = syms
        module_assoc[mod_path] = assoc
        # Load child pub mod declarations
        for child in re.findall(r"^\s*pub\s+mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", text, re.M):
            load_module(mod_path + (child,))

    lib_text = lib_path.read_text(encoding="utf-8")
    module_text[()] = lib_text
    for top_mod in re.findall(r"^\s*pub\s+mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", lib_text, re.M):
        load_module((top_mod,))

    for rs_file in rs_files:
        rel = rs_file.relative_to(rust_root)
        cleaned = strip_rust_comments_and_strings(rs_file.read_text(encoding="utf-8"))
        section = cleaned
        if True:
            # Check `use crate::...`, `use krb_downloader::...`, and `use crate::{...}`
            for m in re.finditer(r"\buse\s+(crate|krb_downloader)::([^;]+);", section):
                parts_list = _parse_use_tree("", m.group(2))
                for parts in parts_list:
                    if not parts or parts[-1] in {"*", "self", "super"}:
                        continue
                    # Find deepest declared module prefix
                    mod_key: tuple[str, ...] | None = None
                    for k in range(len(parts) - 1, 0, -1):
                        cand = tuple(parts[:k])
                        if cand in module_symbols:
                            mod_key = cand
                            break
                    if mod_key is None:
                        if parts[0] not in {mp[0] for mp in module_symbols if mp}:
                            errors.append(f"{rel}: unresolved module `{m.group(1)}::{parts[0]}`")
                        continue
                    remainder = parts[len(mod_key) :]
                    if not remainder or remainder[0] in {"*", "self"}:
                        continue
                    imported = remainder[0]
                    if imported in module_symbols[mod_key] or imported in module_assoc[mod_key]:
                        continue
                    if re.search(rf"\bpub\s+use\b[^;]*\b{re.escape(imported)}\b", module_text.get(mod_key, "")):
                        continue
                    errors.append(
                        f"{rel}: `{m.group(1)}::{'::'.join(parts)}` -> `{imported}` not found in module `{'::'.join(mod_key)}`"
                    )

            # Check qualified calls like `krb_downloader::segment_engine::MirrorList::from_urls(...)`,
            # `crate::protocols::dash::parse_finite_unencrypted_mpd(...)`, or `crate::segment_engine::write_segment_slice(...)`
            for m in re.finditer(
                r"\b(?:crate|krb_downloader)::((?:[A-Za-z0-9_]+::)*[A-Za-z0-9_]+)::([A-Za-z_][A-Za-z0-9_]*)(?:::([A-Za-z_][A-Za-z0-9_]*))?\s*\(",
                section,
            ):
                raw_mod, first, second = m.group(1), m.group(2), m.group(3)
                mod_tuple = tuple(p for p in raw_mod.split("::") if p)
                # Allow if mod_tuple is directly a known module, or drop last segment if it's a type like `storage::LifetimeStatistics::default`
                if mod_tuple not in module_symbols and len(mod_tuple) > 1 and mod_tuple[:-1] in module_symbols:
                    first, second = mod_tuple[-1], first
                    mod_tuple = mod_tuple[:-1]
                if mod_tuple not in module_symbols:
                    if mod_tuple[0] not in {mp[0] for mp in module_symbols if mp}:
                        errors.append(f"{rel}: qualified call references unknown module `{raw_mod}`")
                    continue
                if second is None:
                    if first not in module_symbols[mod_tuple] and first not in module_assoc[mod_tuple]:
                        errors.append(
                            f"{rel}: `{'::'.join(mod_tuple)}::{first}(...)` not declared in module `{raw_mod}`"
                        )
                else:
                    methods = module_assoc[mod_tuple].get(first, set())
                    if second not in methods and second not in module_symbols[mod_tuple]:
                        errors.append(
                            f"{rel}: `{'::'.join(mod_tuple)}::{first}::{second}(...)` not declared in module `{raw_mod}`"
                        )
    return errors


def verify_cargo_manifests(rust_root: Path) -> list[str]:
    """Verify rust/Cargo.toml, fuzz/Cargo.toml, and rust/deny.toml for MSRV/feature/licence bugs."""
    errors: list[str] = []
    cargo_path = rust_root / "Cargo.toml"
    if cargo_path.is_file():
        data = tomllib.loads(cargo_path.read_text(encoding="utf-8"))
        deps = data.get("dependencies", {})
        win_deps = data.get("target", {}).get("cfg(windows)", {}).get("dependencies", {})
        all_deps = set(deps) | set(win_deps)
        if len(data.get("bin", [])) > 1 and not data.get("package", {}).get("default-run"):
            errors.append("Cargo.toml defines multiple [[bin]] targets without `default-run = \"krb-downloader\"`")

        for banned in sorted(FORBIDDEN_CRATES):
            if banned in all_deps:
                errors.append(f"Cargo.toml declares forbidden/C-linked crate `{banned}`")

        required_deps = {
            "egui",
            "ed25519-dalek",
            "keyring",
            "quick-xml",
            "russh",
            "russh-sftp",
            "rustls",
            "rustybuzz",
            "webpki-roots",
        }
        missing_req = sorted(required_deps - set(deps))
        if missing_req:
            errors.append(f"Cargo.toml missing required direct dependencies: {missing_req}")

        # Check tokio has `sync` feature (required by tokio::sync::{watch, Mutex})
        tokio_cfg = deps.get("tokio")
        if isinstance(tokio_cfg, dict):
            feats = set(tokio_cfg.get("features", []))
            if "sync" not in feats:
                errors.append("Cargo.toml `tokio` dependency missing required `sync` feature")
        else:
            errors.append("Cargo.toml `tokio` dependency must explicitly enable `sync` feature")

        # Check suppaftp uses rustls-ring (NOT native-tls or async-rustls-ring)
        sftp_cfg = deps.get("suppaftp")
        if not isinstance(sftp_cfg, dict) or sftp_cfg.get("default-features") is not False:
            errors.append("Cargo.toml `suppaftp` must set `default-features = false`")
        else:
            feats = set(sftp_cfg.get("features", []))
            if "native-tls" in feats or "async-rustls-ring" in feats or "rustls-ring" not in feats:
                errors.append(
                    f"Cargo.toml `suppaftp` features must be ['rustls-ring'] (pure-Rust sync), got {sorted(feats)}"
                )

        # Check rustls uses ring (NOT default aws_lc_rs)
        rustls_cfg = deps.get("rustls")
        if not isinstance(rustls_cfg, dict) or rustls_cfg.get("default-features") is not False or "ring" not in set(rustls_cfg.get("features", [])):
            errors.append("Cargo.toml `rustls` must set `default-features = false, features = ['ring', ...]`")

        # Check keyring does NOT use sync-secret-service (requires C libdbus-1-dev)
        keyring_cfg = deps.get("keyring")
        if isinstance(keyring_cfg, dict):
            kfeats = set(keyring_cfg.get("features", []))
            if "sync-secret-service" in kfeats or "async-secret-service" not in kfeats or "crypto-rust" not in kfeats:
                errors.append(
                    f"Cargo.toml `keyring` must use async-secret-service + crypto-rust (not sync-secret-service), got {sorted(kfeats)}"
                )

        # Check windows-sys enables Win32_Security_Cryptography for BCryptGenRandom
        win_cfg = win_deps.get("windows-sys")
        if isinstance(win_cfg, dict):
            wfeats = set(win_cfg.get("features", []))
            if "Win32_Security_Cryptography" not in wfeats:
                errors.append("Cargo.toml `windows-sys` missing `Win32_Security_Cryptography` feature")

    fuzz_cargo = rust_root / "fuzz/Cargo.toml"
    if fuzz_cargo.is_file():
        fdata = tomllib.loads(fuzz_cargo.read_text(encoding="utf-8"))
        fdeps = fdata.get("dependencies", {})
        if "krb-downloader" not in fdeps:
            errors.append("fuzz/Cargo.toml missing `krb-downloader = { path = \"..\" }` dependency")
        targets = sorted((rust_root / "fuzz/fuzz_targets").glob("*.rs")) if (rust_root / "fuzz/fuzz_targets").is_dir() else []
        if not targets:
            errors.append("fuzz/fuzz_targets missing fuzz target .rs files")
        for target in targets:
            ttext = target.read_text(encoding="utf-8")
            if "krb_downloader::" not in ttext:
                errors.append(f"fuzz target {target.name} does not exercise `krb_downloader::` library parsers")

    deny_path = rust_root / "deny.toml"
    if deny_path.is_file():
        ddata = tomllib.loads(deny_path.read_text(encoding="utf-8"))
        if ddata.get("licenses", {}).get("clarify"):
            errors.append("deny.toml contains [[licenses.clarify]] entries (avoid unverified license-file hashes)")
        denied = {entry.get("name") for entry in ddata.get("bans", {}).get("deny", []) if isinstance(entry, dict)}
        if not {"openssl", "openssl-sys", "native-tls", "aws-lc-sys"}.issubset(denied):
            errors.append(f"deny.toml bans missing required denied crates, got {sorted(str(x) for x in denied)}")

    return errors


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
        errors.extend(find_msrv_let_chains(rs_file, text))

    # Verify every `pub mod foo;` in lib.rs exists on disk (including benchmarks)
    lib_path = rust_root / "src/lib.rs"
    if lib_path.is_file():
        lib_text = lib_path.read_text(encoding="utf-8")
        for mod_name in re.findall(r"^\s*pub\s+mod\s+([a-zA-Z0-9_]+)\s*;", lib_text, re.M):
            if not ((rust_root / f"src/{mod_name}.rs").is_file() or (rust_root / f"src/{mod_name}/mod.rs").is_file()):
                errors.append(f"lib.rs declares `pub mod {mod_name};` but module file is missing")
        if "pub mod benchmarks;" not in lib_text:
            errors.append("lib.rs missing `pub mod benchmarks;` required by tests/benchmark_harness.rs")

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

    errors.extend(verify_cross_module_symbols(rust_root, rs_files))
    errors.extend(verify_cargo_manifests(rust_root))

    # Verify key security & parity invariants present in applied Rust tree
    loopback = (rust_root / "src/loopback.rs").read_text(encoding="utf-8")
    if "127.0.0.1" not in loopback or "constant_time_eq" not in loopback or "BCryptGenRandom" not in loopback:
        errors.append("loopback.rs missing 127.0.0.1 bind, constant_time_eq, or Windows BCryptGenRandom")
    if "application/json" not in loopback or "Vary: Origin" not in loopback:
        errors.append("loopback.rs missing strict Content-Type: application/json or Vary: Origin")
    if "NotoSansDevanagari-Regular.ttf" not in (rust_root / "src/fonts.rs").read_text(encoding="utf-8"):
        errors.append("fonts.rs missing embedded NotoSansDevanagari-Regular.ttf")
    if "ContentProtection" not in (rust_root / "src/protocols/dash.rs").read_text(encoding="utf-8"):
        errors.append("protocols/dash.rs missing DRM ContentProtection refusal")
    dash_src = (rust_root / "src/protocols/dash.rs").read_text(encoding="utf-8")
    if 'String::from("dynamic")' not in dash_src:
        errors.append("protocols/dash.rs must default omitted MPD@type to \"dynamic\" per ISO/IEC 23009-1")
    ftp_src = (rust_root / "src/ftp.rs").read_text(encoding="utf-8")
    if "rustls" not in ftp_src or "parsed.password().is_some()" not in ftp_src:
        errors.append("ftp.rs must use pure-Rust rustls and reject embedded URL passwords")
    rel_src = (rust_root / "src/reliability.rs").read_text(encoding="utf-8")
    if "verify_strict" not in rel_src:
        errors.append("reliability.rs must perform real Ed25519 verify_strict verification")
    imp_cli = rust_root / "src/bin/krb-import-python.rs"
    if imp_cli.is_file() and "--help" not in imp_cli.read_text(encoding="utf-8"):
        errors.append("src/bin/krb-import-python.rs must support --help for 5-binary CLI smoke tests")
    bench_src = (rust_root / "src/benchmarks.rs").read_text(encoding="utf-8")
    if "measure_single_stream_resume_overhead" not in bench_src or "detect_cpu_model" not in bench_src:
        errors.append("src/benchmarks.rs must measure single-stream resume overhead and emit cpu_model")
    gui_src = (rust_root / "src/gui.rs").read_text(encoding="utf-8")
    if "self.refresh_queue_metrics();\n        crate::fonts::install_devanagari_fonts(context);" in gui_src:
        errors.append("gui.rs must not call install_devanagari_fonts on every frame inside update()")
    iss_path = rust_root / "installer/windows.iss"
    if iss_path.is_file():
        iss_text = iss_path.read_text(encoding="utf-8")
        for required_bin in (
            "krb-downloader.exe",
            "krb-downloader-hls.exe",
            "krb-downloader-ftp.exe",
            "krb-downloader-media.exe",
            "NotoSansDevanagari-Regular.ttf",
        ):
            if required_bin not in iss_text:
                errors.append(f"installer/windows.iss missing {required_bin}")
    verify_wf = rust_root.parent / ".github/workflows/rust-verify.yml"
    if verify_wf.is_file():
        wf_text = verify_wf.read_text(encoding="utf-8")
        for required_cmd in (
            "cargo clippy --locked --all-targets -- -D warnings",
            "cargo test --locked --all-targets",
            "cargo audit --file Cargo.lock",
            "cargo deny --locked --config deny.toml",
            "benchmark_harness",
            "compare_benchmarks.py",
            "workflow_dispatch:",
        ):
            if required_cmd not in wf_text:
                errors.append(f".github/workflows/rust-verify.yml missing required gate `{required_cmd}`")
        if "git push" in wf_text:
            errors.append(".github/workflows/rust-verify.yml must never run `git push`")

    return errors


def _split_patch_sections(text: str) -> list[tuple[str, str]]:
    """Split a unified git patch into (target_path, section_text) pairs."""
    sections: list[tuple[str, str]] = []
    current_path = ""
    buf: list[str] = []
    for line in text.splitlines():
        if line.startswith("diff --git "):
            if current_path:
                sections.append((current_path, "\n".join(buf)))
            parts = line.split()
            current_path = parts[-1].removeprefix("b/") if len(parts) >= 4 else line
            buf = [line]
        else:
            buf.append(line)
    if current_path:
        sections.append((current_path, "\n".join(buf)))
    return sections


def verify_patch_directory(patch_dir: Path) -> list[str]:
    errors: list[str] = []
    sha_ref_re = re.compile(r"^[^@]+@[0-9a-f]{40}$")
    for name in EXPECTED_PATCHES:
        p = patch_dir / name
        if not p.is_file():
            errors.append(f"Missing expected patch: {name}")
            continue
        text = p.read_text(encoding="utf-8", errors="ignore")
        sections = _split_patch_sections(text)
        for target_path, sec_text in sections:
            # Security policy checkers (scripts/check_workflows.py, scripts/verify_rust_patches.py)
            # intentionally contain forbidden-token deny-list literals; exclude only those rule files.
            if target_path in ("scripts/check_workflows.py", "scripts/verify_rust_patches.py"):
                continue
            for forbidden in FORBIDDEN_RUST_PATTERNS:
                if forbidden in sec_text:
                    errors.append(f"Forbidden pattern '{forbidden}' found in {name} ({target_path})")
        if name == "08-rust-ci-verification-and-benchmark-gate.patch":
            added_lines = [line[1:] for line in text.splitlines() if line.startswith("+") and not line.startswith("+++")]
            added_text = "\n".join(added_lines)
            if "rust-verify.yml" not in text:
                errors.append("Patch 08 missing .github/workflows/rust-verify.yml")
            if "workflow_dispatch:" not in added_text or "bootstrap_lockfile_and_fmt:" not in added_text:
                errors.append("Patch 08 missing workflow_dispatch / bootstrap_lockfile_and_fmt trigger")
            if "git push" in added_text:
                errors.append("Patch 08 workflow must never run `git push`")
            if "permissions:" not in added_text or "contents: read" not in added_text:
                errors.append("Patch 08 workflow missing least-privilege permissions: contents: read")
            if "HTTP_PROXY:" not in added_text or "--manifest-path fuzz/Cargo.toml" not in added_text:
                errors.append("Patch 08 workflow must isolate CI proxy env vars for loopback tests and pass --manifest-path fuzz/Cargo.toml")
            uses_refs = [
                line.split("uses:", 1)[1].strip().split()[0]
                for line in added_lines
                if "uses:" in line and not line.strip().startswith("#")
            ]
            if not uses_refs:
                errors.append("Patch 08 expected SHA-pinned `uses:` workflow steps")
            for ref in uses_refs:
                if not sha_ref_re.match(ref):
                    errors.append(f"Patch 08 contains unpinned GitHub Action reference: {ref}")
        elif name == "09-sync-workflows-and-rust-ci-hardening.patch":
            added_lines = [line[1:] for line in text.splitlines() if line.startswith("+") and not line.startswith("+++")]
            added_text = "\n".join(added_lines)
            if ".github/workflows/rust.yml" not in text:
                errors.append("Patch 09 missing .github/workflows/rust.yml Linux build header fix")
            if "libx11-dev" not in added_text or "libgl1-mesa-dev" not in added_text:
                errors.append("Patch 09 must install Linux X11/OpenGL dev headers in rust.yml")
            if "HTTP_PROXY:" not in added_text:
                errors.append("Patch 09 must isolate CI proxy env vars in rust.yml")
            for wf in (".github/workflows/ci.yml", ".github/workflows/release.yml", ".github/workflows/security.yml"):
                if wf not in text:
                    errors.append(f"Patch 09 missing synced hardened workflow: {wf}")
            for target_path, sec_text in sections:
                if target_path.startswith(".github/workflows/"):
                    wf_added = "\n".join(
                        line[1:] for line in sec_text.splitlines() if line.startswith("+") and not line.startswith("+++")
                    )
                    if "git push" in wf_added:
                        errors.append(f"Patch 09 workflow {target_path} must never run `git push`")
    return errors


def verify_workflow_directory(workflows_dir: Path) -> list[str]:
    """Validate all workflow YAML files in a directory against repository CI/security policy."""
    errors: list[str] = []
    if not workflows_dir.is_dir():
        return [f"Workflows directory does not exist: {workflows_dir}"]
    scripts_dir = str(Path(__file__).resolve().parent)
    if scripts_dir not in sys.path:
        sys.path.insert(0, scripts_dir)
    import check_workflows  # noqa: PLC0415

    wf_files = sorted(workflows_dir.glob("*.yml"))
    if not wf_files:
        return [f"No workflow YAML files found in {workflows_dir}"]
    for wf in wf_files:
        errs = check_workflows.validate_workflow_file(wf, wf.read_text(encoding="utf-8"))
        errors.extend(errs)
    return errors


def verify_browser_extension(ext_dir: Path) -> list[str]:
    errors: list[str] = []
    bg = (ext_dir / "background.js").read_text(encoding="utf-8")
    if "http://127.0.0.1:8765/download" not in bg:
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


def verify_sequential_apply_from_ref(
    repo_root: Path,
    base_ref: str,
    patch_dir: Path,
    deny_src: Path | None = None,
) -> list[str]:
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
        if deny_src is not None and deny_src.is_file():
            shutil.copy2(deny_src, tmp_path / "rust/deny.toml")
        errors.extend(verify_applied_rust_tree(tmp_path / "rust"))
        wf_dir = tmp_path / ".github/workflows"
        if wf_dir.is_dir():
            errors.extend(verify_workflow_directory(wf_dir))
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify KRB DOWNLOADER Rust 2.x patch bundle.")
    parser.add_argument("--patch-dir", type=Path, default=PATCH_DIR)
    parser.add_argument("--applied-rust-dir", type=Path, default=None)
    parser.add_argument("--workflows-dir", type=Path, default=None)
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
    if args.workflows_dir is not None:
        errors.extend(verify_workflow_directory(args.workflows_dir))
    if args.base_ref is not None:
        errors.extend(
            verify_sequential_apply_from_ref(
                args.repo_root,
                args.base_ref,
                args.patch_dir,
                deny_src=args.patch_dir / "cargo-deny.toml",
            )
        )

    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1
    print("Rust 2.x patch bundle static verification PASSED.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
