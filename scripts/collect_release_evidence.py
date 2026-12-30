#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic, privacy-safe release evidence collector for KRB DOWNLOADER.

Supports `docs/RELEASE_CHECKLIST.md` and `docs/SECURITY_LEGAL_REVIEW.md` (Issue #1) by:
1. Capturing exact repository, version, Python, and OS metadata (never reading secrets or tokens).
2. Verifying a built installer binary against `SHA256SUMS.txt` (`--installer` + `--checksums`).
3. Optionally running the automated local verification suite (`--run-gates`) or ingesting a
   previously generated gate JSON report (`--gates-json`).
4. Emitting an auditable `release-evidence.json` and `release-evidence.md` that explicitly keeps
   all unexecuted Rust gates (`UNVERIFIED / NOT MEASURED`) and human Windows VM, browser E2E,
   interoperability, trademark, and legal sign-off gates unchecked (`PENDING_MANUAL` / `PENDING_LEGAL`).

Honesty & privacy contract:
- Never fabricates Rust compilation/benchmark results, Windows VM QA, browser E2E, or legal sign-off.
- Never marks `release_ready: true` while any automated or human/legal gate remains unverified.
- Never inspects environment variables or writes tokens, cookies, passwords, or signed URLs.
"""
from __future__ import annotations

import argparse
from datetime import datetime, UTC
import hashlib
import json
from pathlib import Path
import platform
import re
import subprocess
import sys
import time
from typing import Any

ROOT = Path(__file__).resolve().parents[1]

AUTOMATED_GATES: tuple[tuple[str, tuple[str, ...]], ...] = (
    ("check_docs", ("scripts/check_docs.py", "--root", ".")),
    ("check_licenses", ("scripts/check_licenses.py", "--root", ".")),
    ("check_workflows", ("scripts/check_workflows.py", "--workflows-dir", ".github/workflows")),
    ("check_parity_matrix", ("scripts/check_parity_matrix.py", "--repo", ".")),
    ("audit_dependencies", ("scripts/audit_dependencies.py", "--strict-licenses")),
    ("verify_local_protocols", ("scripts/verify_local_protocols.py",)),
    ("verify_python_migration_compat", ("scripts/verify_python_migration_compat.py",)),
    ("verify_rust_patches", ("scripts/verify_rust_patches.py",)),
)

MANUAL_AND_EXTERNAL_GATES: tuple[dict[str, str], ...] = (
    {
        "id": "windows_10_clean_vm_qa",
        "category": "Windows manual QA",
        "status": "PENDING_MANUAL",
        "description": "Clean Windows 10 VM install, local rights-cleared download, close & relaunch.",
    },
    {
        "id": "windows_11_clean_vm_qa",
        "category": "Windows manual QA",
        "status": "PENDING_MANUAL",
        "description": "Clean Windows 11 VM install, local rights-cleared download, close & relaunch.",
    },
    {
        "id": "devanagari_hidpi_theme_qa",
        "category": "Windows manual QA",
        "status": "PENDING_MANUAL",
        "description": "Verify Nepali/English/Hindi text, Devanagari rendering, HiDPI, and dark/light themes.",
    },
    {
        "id": "package_inspection_locales_themes_tls",
        "category": "Automated / manual packaging",
        "status": "PENDING_MANUAL",
        "description": "Inspect built installer bundle for required locales, themes, GUI assets, and TLS certs.",
    },
    {
        "id": "codeql_finding_triage_disposition",
        "category": "Security review",
        "status": "PENDING_MANUAL",
        "description": "Review CodeQL security-extended findings and record explicit reviewer disposition.",
    },
    {
        "id": "independent_ftp_ftps_hls_interop",
        "category": "Protocol interoperability",
        "status": "PENDING_MANUAL",
        "description": "Independent FTP/FTPS certificate validation & protected data channel plus rights-cleared finite HLS.",
    },
    {
        "id": "browser_extension_pairing_e2e",
        "category": "Browser extension review",
        "status": "PENDING_MANUAL",
        "description": "Real Chrome, Edge, and temporary Firefox extension pairing and context-menu verification.",
    },
    {
        "id": "rust_2x_compile_audit_and_benchmarks",
        "category": "Rust 2.x verification",
        "status": "UNVERIFIED / NOT MEASURED",
        "description": "Rust 1.85.1+ cargo fmt/clippy/test/audit/deny/installer & same-machine Python vs Rust benchmarks on rust-v2-rewrite.",
    },
    {
        "id": "trademark_clearance_krb_downloader",
        "category": "Legal & trademark",
        "status": "PENDING_LEGAL",
        "description": "Trademark search and clearance review for 'KRB DOWNLOADER' in target distribution jurisdictions.",
    },
    {
        "id": "qualified_legal_and_privacy_review",
        "category": "Legal & privacy",
        "status": "PENDING_LEGAL",
        "description": "Independent legal/privacy review of THIRD_PARTY_NOTICES.md, FFmpeg LGPL boundary, disclaimers, and privacy statement.",
    },
)


def read_app_version(repo_root: Path = ROOT) -> str:
    """Read `__version__` directly from `src/krb_downloader/_meta.py` without importing GUI deps."""
    meta_file = repo_root / "src/krb_downloader/_meta.py"
    if not meta_file.is_file():
        return "UNKNOWN"
    text = meta_file.read_text(encoding="utf-8")
    match = re.search(r'^__version__\s*=\s*["\']([^"\']+)["\']', text, re.M)
    return match.group(1) if match else "UNKNOWN"


def collect_repo_metadata(repo_root: Path = ROOT) -> dict[str, Any]:
    git_bin = "git"
    branch: str | None = None
    head_sha: str | None = None
    working_tree_clean: bool | None = None
    if (repo_root / ".git").exists():
        b = subprocess.run(  # noqa: S603
            [git_bin, "branch", "--show-current"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
        if b.returncode == 0:
            branch = b.stdout.strip() or None
        h = subprocess.run(  # noqa: S603
            [git_bin, "rev-parse", "HEAD"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
        if h.returncode == 0:
            head_sha = h.stdout.strip() or None
        s = subprocess.run(  # noqa: S603
            [git_bin, "status", "--porcelain"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
        if s.returncode == 0:
            working_tree_clean = not bool(s.stdout.strip())

    return {
        "app_version": read_app_version(repo_root),
        "git_branch": branch,
        "git_commit": head_sha,
        "working_tree_clean": working_tree_clean,
        "python_version": platform.python_version(),
        "os": platform.system().lower(),
        "os_release": platform.release(),
        "arch": platform.machine(),
        "generated_at_utc": datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }


def parse_sha256sums(text: str) -> dict[str, str]:
    """Parse standard `sha256sum` lines (`<64-hex>  filename` or `<64-hex> *filename`)."""
    entries: dict[str, str] = {}
    hex_re = re.compile(r"^[0-9a-fA-F]{64}$")
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            continue
        digest, filename = parts[0], parts[1].strip()
        if filename.startswith("*"):
            filename = filename[1:].strip()
        filename = filename.lstrip("./")
        if hex_re.match(digest) and filename:
            entries[filename] = digest.lower()
    return entries


def verify_installer_checksum(
    installer_path: Path | None,
    checksums_path: Path | None,
) -> dict[str, Any]:
    """Compute installer SHA-256 and verify against SHA256SUMS.txt when supplied."""
    if installer_path is None:
        return {
            "status": "NOT_VERIFIED",
            "installer_filename": None,
            "size_bytes": None,
            "computed_sha256": None,
            "expected_sha256": None,
            "checksums_file_present": bool(checksums_path and checksums_path.is_file()),
            "detail": "No --installer file supplied; installer SHA-256 verification is pending.",
        }

    if not installer_path.is_file():
        return {
            "status": "FILE_NOT_FOUND",
            "installer_filename": installer_path.name,
            "size_bytes": None,
            "computed_sha256": None,
            "expected_sha256": None,
            "checksums_file_present": bool(checksums_path and checksums_path.is_file()),
            "detail": f"Installer file not found: {installer_path.name}",
        }

    h = hashlib.sha256()
    size_bytes = 0
    with installer_path.open("rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
            size_bytes += len(chunk)
    computed = h.hexdigest()

    if checksums_path is None:
        return {
            "status": "COMPUTED_WITHOUT_CHECKSUMS_FILE",
            "installer_filename": installer_path.name,
            "size_bytes": size_bytes,
            "computed_sha256": computed,
            "expected_sha256": None,
            "checksums_file_present": False,
            "detail": "Computed SHA-256 of installer; supply --checksums SHA256SUMS.txt to verify match.",
        }

    if not checksums_path.is_file():
        return {
            "status": "CHECKSUMS_FILE_NOT_FOUND",
            "installer_filename": installer_path.name,
            "size_bytes": size_bytes,
            "computed_sha256": computed,
            "expected_sha256": None,
            "checksums_file_present": False,
            "detail": f"Checksums file not found: {checksums_path.name}",
        }

    expected_map = parse_sha256sums(checksums_path.read_text(encoding="utf-8", errors="replace"))
    expected = expected_map.get(installer_path.name)
    if expected is None:
        return {
            "status": "CHECKSUM_ENTRY_NOT_FOUND",
            "installer_filename": installer_path.name,
            "size_bytes": size_bytes,
            "computed_sha256": computed,
            "expected_sha256": None,
            "checksums_file_present": True,
            "detail": f"No SHA-256 entry for '{installer_path.name}' in {checksums_path.name}.",
        }

    if computed == expected:
        return {
            "status": "VERIFIED_MATCH",
            "installer_filename": installer_path.name,
            "size_bytes": size_bytes,
            "computed_sha256": computed,
            "expected_sha256": expected,
            "checksums_file_present": True,
            "detail": f"SHA-256 matches {checksums_path.name}.",
        }

    return {
        "status": "MISMATCH",
        "installer_filename": installer_path.name,
        "size_bytes": size_bytes,
        "computed_sha256": computed,
        "expected_sha256": expected,
        "checksums_file_present": True,
        "detail": f"SHA-256 MISMATCH for '{installer_path.name}' against {checksums_path.name}.",
    }


def run_automated_gates(repo_root: Path = ROOT) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = []
    for name, rel_cmd in AUTOMATED_GATES:
        cmd = [sys.executable, *rel_cmd]
        if not (repo_root / rel_cmd[0]).is_file():
            results.append(
                {
                    "name": name,
                    "command": " ".join((Path(sys.executable).name, *rel_cmd)),
                    "status": "SKIPPED",
                    "returncode": None,
                    "duration_s": 0.0,
                    "summary": f"{rel_cmd[0]} not present.",
                }
            )
            continue
        t0 = time.monotonic()
        proc = subprocess.run(  # noqa: S603
            cmd,
            cwd=repo_root,
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
        dur = round(time.monotonic() - t0, 3)
        raw_out = (proc.stdout.strip() or proc.stderr.strip())
        lines = [ln.strip() for ln in raw_out.splitlines() if ln.strip()]
        if lines and lines[-1] in ("}", "]", "{") and len(lines) >= 2:
            # Compact JSON or trailing closing brace: pick a concise informative line
            picked = next((ln for ln in reversed(lines) if ln not in ("}", "]", "{")), lines[-1])
            summary = picked[:240]
        else:
            summary = lines[-1][:240] if lines else f"exit code {proc.returncode}"
        results.append(
            {
                "name": name,
                "command": " ".join((Path(sys.executable).name, *rel_cmd)),
                "status": "PASSED" if proc.returncode == 0 else "FAILED",
                "returncode": proc.returncode,
                "duration_s": dur,
                "summary": summary,
            }
        )
    return results


def load_gates_json(path: Path) -> list[dict[str, Any]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    raw_gates = data.get("gates", [])
    if not isinstance(raw_gates, list):
        raise ValueError("Invalid gates JSON: expected a top-level 'gates' list.")
    cleaned: list[dict[str, Any]] = []
    for item in raw_gates:
        if not isinstance(item, dict) or "name" not in item or "status" not in item:
            raise ValueError("Invalid gate entry in gates JSON.")
        cleaned.append(
            {
                "name": str(item["name"]),
                "command": str(item.get("command", "")),
                "status": str(item["status"]),
                "returncode": item.get("returncode"),
                "duration_s": float(item.get("duration_s", 0.0)),
                "summary": str(item.get("summary", "")),
            }
        )
    return cleaned


def collect_release_evidence(
    repo_root: Path = ROOT,
    installer_path: Path | None = None,
    checksums_path: Path | None = None,
    run_gates: bool = False,
    gates_json_path: Path | None = None,
) -> dict[str, Any]:
    metadata = collect_repo_metadata(repo_root)
    installer_info = verify_installer_checksum(installer_path, checksums_path)

    if run_gates:
        gates = run_automated_gates(repo_root)
        gates_source = "executed_locally"
    elif gates_json_path is not None:
        gates = load_gates_json(gates_json_path)
        gates_source = f"loaded_from:{gates_json_path.name}"
    else:
        gates = [
            {
                "name": name,
                "command": " ".join((Path(sys.executable).name, *rel_cmd)),
                "status": "NOT_RUN",
                "returncode": None,
                "duration_s": 0.0,
                "summary": "Run with --run-gates to execute locally.",
            }
            for name, rel_cmd in AUTOMATED_GATES
        ]
        gates_source = "not_run"

    manual_gates = [dict(g) for g in MANUAL_AND_EXTERNAL_GATES]
    all_automated_passed = bool(gates) and all(g["status"] == "PASSED" for g in gates)
    installer_verified = installer_info["status"] == "VERIFIED_MATCH"
    all_manual_approved = all(g["status"] == "APPROVED" for g in manual_gates)

    # Strict honesty invariant: release_ready can NEVER be true while manual/legal gates are pending.
    release_ready = all_automated_passed and installer_verified and all_manual_approved

    return {
        "schema_version": 1,
        "metadata": metadata,
        "installer_verification": installer_info,
        "automated_gates_source": gates_source,
        "automated_gates": gates,
        "manual_and_external_gates": manual_gates,
        "summary": {
            "automated_all_passed": all_automated_passed,
            "installer_checksum_verified": installer_verified,
            "manual_and_legal_all_approved": all_manual_approved,
            "release_ready": release_ready,
            "honesty_note": (
                "Automated evidence collection never substitutes for Windows 10/11 clean VM QA, "
                "real browser extension pairing, independent FTP/FTPS/HLS interoperability, "
                "Rust 2.x cargo verification/benchmarks, trademark clearance, or qualified legal review."
            ),
        },
    }


def render_markdown_evidence(report: dict[str, Any]) -> str:
    m = report["metadata"]
    inst = report["installer_verification"]
    s = report["summary"]
    lines = [
        "# KRB DOWNLOADER Release Evidence Report",
        "",
        "## Repository & Build Identity",
        "",
        f"- **Generated (UTC):** `{m['generated_at_utc']}`",
        f"- **App version:** `{m['app_version']}`",
        f"- **Git branch:** `{m['git_branch']}`",
        f"- **Git commit:** `{m['git_commit']}`",
        f"- **Working tree clean:** `{m['working_tree_clean']}`",
        f"- **Host / Python:** `{m['os']} {m['os_release']} ({m['arch']})` / `Python {m['python_version']}`",
        f"- **Release ready:** `{'YES' if s['release_ready'] else 'NO (pending required verification/sign-off gates)'}`",
        "",
        "## Installer SHA-256 Verification",
        "",
        f"- **Status:** `{inst['status']}`",
        f"- **Installer file:** `{inst['installer_filename'] or 'N/A'}`",
        f"- **Size (bytes):** `{inst['size_bytes'] if inst['size_bytes'] is not None else 'N/A'}`",
        f"- **Computed SHA-256:** `{inst['computed_sha256'] or 'N/A'}`",
        f"- **Expected SHA-256:** `{inst['expected_sha256'] or 'N/A'}`",
        f"- **Detail:** {inst['detail']}",
        "",
        f"## Automated Verification Gates (`{report['automated_gates_source']}`)",
        "",
        "| Gate | Status | Duration (s) | Summary |",
        "|---|---|---:|---|",
    ]
    for g in report["automated_gates"]:
        lines.append(f"| `{g['name']}` | **{g['status']}** | {g['duration_s']:.3f} | {g['summary']} |")

    lines.extend(
        [
            "",
            "## Manual, External & Legal Sign-Off Gates (Unchecked Until Verified)",
            "",
        ]
    )
    for g in report["manual_and_external_gates"]:
        lines.append(f"- [ ] `{g['id']}` ({g['category']}) — **{g['status']}**: {g['description']}")

    lines.extend(
        [
            "",
            "> **Honesty notice:** " + s["honesty_note"],
            "",
        ]
    )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description="Collect auditable, privacy-safe KRB DOWNLOADER release evidence.")
    parser.add_argument("--repo-root", type=Path, default=ROOT)
    parser.add_argument("--installer", type=Path, default=None, help="Path to built installer file (e.g. KRB-DOWNLOADER-Setup.exe).")
    parser.add_argument("--checksums", type=Path, default=None, help="Path to SHA256SUMS.txt.")
    parser.add_argument("--run-gates", action="store_true", help="Run the automated local verification scripts.")
    parser.add_argument("--gates-json", type=Path, default=None, help="Load gate results from a previously saved JSON report.")
    parser.add_argument("--out-json", type=Path, default=None, help="Write machine-readable release evidence JSON.")
    parser.add_argument("--out-md", type=Path, default=None, help="Write human-readable Markdown release evidence.")
    args = parser.parse_args()

    report = collect_release_evidence(
        repo_root=args.repo_root,
        installer_path=args.installer,
        checksums_path=args.checksums,
        run_gates=args.run_gates,
        gates_json_path=args.gates_json,
    )
    md = render_markdown_evidence(report)
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if args.out_md:
        args.out_md.parent.mkdir(parents=True, exist_ok=True)
        args.out_md.write_text(md, encoding="utf-8")
    print(md)

    inst_status = report["installer_verification"]["status"]
    if inst_status in ("MISMATCH", "FILE_NOT_FOUND", "CHECKSUMS_FILE_NOT_FOUND", "CHECKSUM_ENTRY_NOT_FOUND"):
        return 1
    if any(g["status"] == "FAILED" for g in report["automated_gates"]):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
