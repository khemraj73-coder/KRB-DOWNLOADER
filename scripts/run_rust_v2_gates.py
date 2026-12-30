# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""1-command Rust 2.x execution, lockfile bootstrap, verification & benchmark gate runner.

Honesty contract:
- Never fabricates passing Rust build/clippy/test/audit/deny/installer/benchmark results.
- Missing toolchains or skipped gates are explicitly recorded as UNAVAILABLE / SKIPPED / NOT MEASURED.
- Never runs `git push` and refuses `--apply-patches` unless checked out on `rust-v2-rewrite` with a clean tree.
"""
from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
from datetime import datetime, UTC
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import time
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
MIN_RUST_VERSION = (1, 85, 1)
CLI_BINARIES = (
    "krb-downloader",
    "krb-downloader-hls",
    "krb-downloader-ftp",
    "krb-downloader-media",
    "krb-import-python",
)


@dataclass
class GateResult:
    name: str
    command: str
    status: str  # PASSED | FAILED | SKIPPED | UNAVAILABLE | NOT MEASURED
    returncode: int | None
    duration_s: float
    summary: str


def parse_rustc_version(text: str) -> tuple[int, int, int] | None:
    m = re.search(r"rustc\s+(\d+)\.(\d+)\.(\d+)", text)
    if not m:
        return None
    return (int(m.group(1)), int(m.group(2)), int(m.group(3)))


def detect_environment(repo_root: Path = ROOT) -> dict[str, Any]:
    tools = {
        "rustc": shutil.which("rustc"),
        "cargo": shutil.which("cargo"),
        "cargo-audit": shutil.which("cargo-audit"),
        "cargo-deny": shutil.which("cargo-deny"),
        "rustup": shutil.which("rustup"),
        "git": shutil.which("git"),
        "python3": sys.executable,
    }
    rustc_version_raw: str | None = None
    rustc_tuple: tuple[int, int, int] | None = None
    if tools["rustc"]:
        proc = subprocess.run(  # noqa: S603
            [tools["rustc"], "--version"],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0:
            rustc_version_raw = proc.stdout.strip()
            rustc_tuple = parse_rustc_version(rustc_version_raw)

    branch: str | None = None
    dirty: bool | None = None
    head_sha: str | None = None
    if tools["git"] and (repo_root / ".git").exists():
        b_proc = subprocess.run(  # noqa: S603
            [tools["git"], "branch", "--show-current"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
        if b_proc.returncode == 0:
            branch = b_proc.stdout.strip() or None
        s_proc = subprocess.run(  # noqa: S603
            [tools["git"], "status", "--porcelain"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
        if s_proc.returncode == 0:
            dirty = bool(s_proc.stdout.strip())
        h_proc = subprocess.run(  # noqa: S603
            [tools["git"], "rev-parse", "HEAD"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
        if h_proc.returncode == 0:
            head_sha = h_proc.stdout.strip() or None

    cpu_model = platform.processor() or ""
    cpuinfo = Path("/proc/cpuinfo")
    if not cpu_model and cpuinfo.is_file():
        for line in cpuinfo.read_text(encoding="utf-8", errors="ignore").splitlines():
            if line.lower().startswith("model name"):
                cpu_model = line.split(":", 1)[1].strip()
                break

    has_nightly = False
    if tools["rustup"]:
        n_proc = subprocess.run(  # noqa: S603
            [tools["rustup"], "toolchain", "list"],
            capture_output=True,
            text=True,
            check=False,
        )
        has_nightly = n_proc.returncode == 0 and "nightly" in n_proc.stdout

    return {
        "os": platform.platform(),
        "system": platform.system().lower(),
        "arch": platform.machine(),
        "cpu_model": cpu_model or "unknown",
        "python_version": platform.python_version(),
        "branch": branch,
        "head_sha": head_sha,
        "working_tree_dirty": dirty,
        "tools": tools,
        "rustc_version": rustc_version_raw,
        "rustc_tuple": list(rustc_tuple) if rustc_tuple else None,
        "meets_msrv_1_85_1": bool(rustc_tuple and rustc_tuple >= MIN_RUST_VERSION),
        "has_nightly": has_nightly,
    }


def _run_step(
    name: str,
    cmd: list[str],
    cwd: Path,
    timeout: int = 600,
    env: dict[str, str] | None = None,
) -> GateResult:
    cmd_str = " ".join(cmd)
    t0 = time.monotonic()
    try:
        proc = subprocess.run(  # noqa: S603
            cmd,
            cwd=cwd,
            env=env,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        dur = round(time.monotonic() - t0, 3)
        tail = ((proc.stdout or "") + "\n" + (proc.stderr or "")).strip().splitlines()
        snippet = " | ".join(line.strip() for line in tail[-4:] if line.strip())[:400]
        status = "PASSED" if proc.returncode == 0 else "FAILED"
        return GateResult(name=name, command=cmd_str, status=status, returncode=proc.returncode, duration_s=dur, summary=snippet)
    except subprocess.TimeoutExpired:
        dur = round(time.monotonic() - t0, 3)
        return GateResult(name=name, command=cmd_str, status="FAILED", returncode=None, duration_s=dur, summary=f"Timed out after {timeout}s")


def run_rust_v2_gates(
    repo_root: Path = ROOT,
    rust_dir: Path | None = None,
    dry_run: bool = False,
    apply_patches: bool = False,
    skip_benchmarks: bool = False,
    skip_fuzz: bool = False,
    skip_windows_installer: bool = False,
    timeout: int = 600,
) -> dict[str, Any]:
    env_info = detect_environment(repo_root)
    target_rust_dir = (rust_dir or (repo_root / "rust")).resolve()
    gates: list[GateResult] = []

    has_rust = bool(env_info["tools"]["rustc"] and env_info["tools"]["cargo"])
    patch_script = repo_root / "docs/rust-v2-patches/apply_all_on_rust_branch.sh"

    # 1. Optional patch application (guarded strictly to rust-v2-rewrite & clean tree)
    if apply_patches:
        if env_info["branch"] != "rust-v2-rewrite":
            gates.append(
                GateResult(
                    name="apply_patches_01_to_08",
                    command=f"{patch_script} --apply",
                    status="FAILED",
                    returncode=1,
                    duration_s=0.0,
                    summary=f"Refused: current branch is '{env_info['branch']}', must be 'rust-v2-rewrite'.",
                )
            )
        elif env_info["working_tree_dirty"]:
            gates.append(
                GateResult(
                    name="apply_patches_01_to_08",
                    command=f"{patch_script} --apply",
                    status="FAILED",
                    returncode=1,
                    duration_s=0.0,
                    summary="Refused: working tree is not clean.",
                )
            )
        elif dry_run:
            gates.append(
                GateResult(
                    name="apply_patches_01_to_08",
                    command=f"{patch_script} --apply",
                    status="SKIPPED",
                    returncode=None,
                    duration_s=0.0,
                    summary="Dry-run mode: patch application skipped.",
                )
            )
        else:
            gates.append(_run_step("apply_patches_01_to_08", ["bash", str(patch_script), "--apply"], repo_root, timeout=120))
    else:
        gates.append(
            GateResult(
                name="apply_patches_01_to_08",
                command=f"{patch_script} --dry-run",
                status="SKIPPED",
                returncode=None,
                duration_s=0.0,
                summary="Run with --apply-patches on 'rust-v2-rewrite' to apply 01..09.",
            )
        )

    # 2. Toolchain check
    if not has_rust:
        gates.append(
            GateResult(
                name="rust_toolchain_check",
                command="rustc --version && cargo --version",
                status="UNAVAILABLE",
                returncode=None,
                duration_s=0.0,
                summary="rustc/cargo not installed in this environment; Rust gates remain UNVERIFIED / NOT MEASURED.",
            )
        )
    elif not env_info["meets_msrv_1_85_1"]:
        gates.append(
            GateResult(
                name="rust_toolchain_check",
                command="rustc --version && cargo --version",
                status="FAILED",
                returncode=1,
                duration_s=0.0,
                summary=f"Rust toolchain {env_info['rustc_version']} is below required MSRV 1.85.1.",
            )
        )
    else:
        gates.append(
            GateResult(
                name="rust_toolchain_check",
                command="rustc --version && cargo --version",
                status="PASSED",
                returncode=0,
                duration_s=0.0,
                summary=f"Detected {env_info['rustc_version']} (>= 1.85.1).",
            )
        )

    rust_ready = (
        has_rust
        and env_info["meets_msrv_1_85_1"]
        and (target_rust_dir / "Cargo.toml").is_file()
        and not dry_run
    )
    unavail_reason = (
        "Dry-run mode: command not executed."
        if dry_run
        else (
            "rustc/cargo unavailable in this environment (UNVERIFIED / NOT MEASURED)."
            if not has_rust
            else (
                "Patched rust/Cargo.toml not found at target directory (apply 01..09 on rust-v2-rewrite first)."
                if not (target_rust_dir / "Cargo.toml").is_file()
                else "Rust toolchain below MSRV 1.85.1."
            )
        )
    )

    cargo = env_info["tools"]["cargo"] or "cargo"
    clippy = cargo
    ext = ".exe" if env_info["system"] == "windows" else ""

    def unavail(name: str, cmd: str, status: str = "NOT MEASURED") -> GateResult:
        return GateResult(name=name, command=cmd, status=status, returncode=None, duration_s=0.0, summary=unavail_reason)

    # 3. Lockfile & formatting
    if rust_ready:
        gates.append(_run_step("generate_lockfile", [cargo, "generate-lockfile"], target_rust_dir, timeout=timeout))
        gates.append(_run_step("cargo_fmt_check", [cargo, "fmt", "--all", "--", "--check"], target_rust_dir, timeout=timeout))
    else:
        gates.append(unavail("generate_lockfile", "cargo generate-lockfile"))
        gates.append(unavail("cargo_fmt_check", "cargo fmt --all -- --check"))

    # 4. Clippy -D warnings
    if rust_ready:
        gates.append(
            _run_step(
                "cargo_clippy_deny_warnings",
                [clippy, "clippy", "--locked", "--all-targets", "--", "-D", "warnings"],
                target_rust_dir,
                timeout=timeout,
            )
        )
    else:
        gates.append(unavail("cargo_clippy_deny_warnings", "cargo clippy --locked --all-targets -- -D warnings"))

    # 5. Unit & integration tests
    if rust_ready:
        gates.append(_run_step("cargo_test_all_targets", [cargo, "test", "--locked", "--all-targets"], target_rust_dir, timeout=timeout))
    else:
        gates.append(unavail("cargo_test_all_targets", "cargo test --locked --all-targets"))

    # 6. Release build & 5-binary CLI smoke test
    if rust_ready:
        build_res = _run_step("cargo_build_release", [cargo, "build", "--locked", "--release"], target_rust_dir, timeout=timeout)
        gates.append(build_res)
        if build_res.status == "PASSED":
            bin_dir = target_rust_dir / "target" / "release"
            smoke_failed = False
            for bin_name in CLI_BINARIES:
                bin_path = bin_dir / f"{bin_name}{ext}"
                if not bin_path.is_file():
                    gates.append(GateResult(f"cli_help_{bin_name}", str(bin_path), "FAILED", 1, 0.0, "Release binary missing"))
                    smoke_failed = True
                else:
                    r = _run_step(f"cli_help_{bin_name}", [str(bin_path), "--help"], target_rust_dir, timeout=30)
                    gates.append(r)
                    if r.status != "PASSED":
                        smoke_failed = True
            if not smoke_failed:
                pass
        else:
            for bin_name in CLI_BINARIES:
                gates.append(GateResult(f"cli_help_{bin_name}", f"{bin_name}{ext} --help", "SKIPPED", None, 0.0, "Release build did not succeed."))
    else:
        gates.append(unavail("cargo_build_release", "cargo build --locked --release"))
        for bin_name in CLI_BINARIES:
            gates.append(unavail(f"cli_help_{bin_name}", f"./target/release/{bin_name}{ext} --help"))

    # 7. cargo audit
    cargo_audit = env_info["tools"]["cargo-audit"]
    if rust_ready and cargo_audit:
        gates.append(_run_step("cargo_audit", [cargo_audit, "audit", "--file", "Cargo.lock"], target_rust_dir, timeout=timeout))
    else:
        reason = "cargo-audit not installed." if (rust_ready and not cargo_audit) else unavail_reason
        gates.append(GateResult("cargo_audit", "cargo audit --file Cargo.lock", "UNAVAILABLE" if (rust_ready and not cargo_audit) else "NOT MEASURED", None, 0.0, reason))

    # 8. cargo deny
    cargo_deny = env_info["tools"]["cargo-deny"]
    if rust_ready and cargo_deny:
        gates.append(
            _run_step(
                "cargo_deny",
                [cargo_deny, "deny", "--locked", "--config", "deny.toml", "check", "licenses", "bans", "sources"],
                target_rust_dir,
                timeout=timeout,
            )
        )
    else:
        reason = "cargo-deny not installed." if (rust_ready and not cargo_deny) else unavail_reason
        gates.append(
            GateResult(
                "cargo_deny",
                "cargo deny --locked --config deny.toml check licenses bans sources",
                "UNAVAILABLE" if (rust_ready and not cargo_deny) else "NOT MEASURED",
                None,
                0.0,
                reason,
            )
        )

    # 9. Nightly fuzz check
    fuzz_manifest = target_rust_dir / "fuzz" / "Cargo.toml"
    if skip_fuzz:
        gates.append(GateResult("fuzz_compile_check", "cargo +nightly check --manifest-path fuzz/Cargo.toml", "SKIPPED", None, 0.0, "Skipped via --skip-fuzz."))
    elif rust_ready and env_info["has_nightly"] and fuzz_manifest.is_file():
        gates.append(_run_step("fuzz_compile_check", [cargo, "+nightly", "check", "--manifest-path", str(fuzz_manifest)], target_rust_dir, timeout=timeout))
    else:
        gates.append(
            GateResult(
                "fuzz_compile_check",
                "cargo +nightly check --manifest-path fuzz/Cargo.toml",
                "UNAVAILABLE" if (rust_ready and not env_info["has_nightly"]) else "NOT MEASURED",
                None,
                0.0,
                "Nightly toolchain not installed." if (rust_ready and not env_info["has_nightly"]) else unavail_reason,
            )
        )

    # 10. Same-machine Python vs Rust benchmark comparison
    if skip_benchmarks:
        gates.append(GateResult("same_machine_benchmarks", "benchmark_baseline.py + benchmark_harness + compare_benchmarks.py", "SKIPPED", None, 0.0, "Skipped via --skip-benchmarks."))
    elif rust_ready:
        py_json = repo_root / "python-baseline.json"
        rs_json = repo_root / "rust-benchmark.json"
        cmp_json = repo_root / "benchmark-comparison.json"
        cmp_md = repo_root / "BENCHMARKS-comparison.md"
        py_script = repo_root / "scripts/benchmark_baseline.py"
        cmp_script = repo_root / "scripts/compare_benchmarks.py"
        if py_script.is_file() and cmp_script.is_file():
            t0_py = time.monotonic()
            py_proc = subprocess.run(  # noqa: S603
                [sys.executable, str(py_script), "--json"],
                cwd=repo_root,
                capture_output=True,
                text=True,
                timeout=timeout,
                check=False,
            )
            dur_py = round(time.monotonic() - t0_py, 3)
            if py_proc.returncode == 0:
                py_json.write_text(py_proc.stdout, encoding="utf-8")
                gates.append(
                    GateResult(
                        name="python_baseline_benchmark",
                        command=f"{sys.executable} {py_script} --json",
                        status="PASSED",
                        returncode=0,
                        duration_s=dur_py,
                        summary=f"Wrote {py_json.name}",
                    )
                )
            else:
                gates.append(
                    GateResult(
                        name="python_baseline_benchmark",
                        command=f"{sys.executable} {py_script} --json",
                        status="FAILED",
                        returncode=py_proc.returncode,
                        duration_s=dur_py,
                        summary=(py_proc.stderr or py_proc.stdout).strip()[:400],
                    )
                )
            bin_path = target_rust_dir / "target" / "release" / f"krb-downloader{ext}"
            bench_env = os.environ.copy()
            bench_env["KRB_BENCH_BIN"] = str(bin_path)
            bench_env["KRB_BENCH_JSON_OUT"] = str(rs_json)
            gates.append(
                _run_step(
                    "rust_benchmark_harness",
                    [cargo, "test", "--locked", "--release", "--test", "benchmark_harness", "--", "--nocapture"],
                    target_rust_dir,
                    timeout=timeout,
                    env=bench_env,
                )
            )
            if py_json.is_file() and rs_json.is_file():
                gates.append(
                    _run_step(
                        "compare_benchmarks",
                        [
                            sys.executable,
                            str(cmp_script),
                            "--python-json",
                            str(py_json),
                            "--rust-json",
                            str(rs_json),
                            "--out-json",
                            str(cmp_json),
                            "--out-md",
                            str(cmp_md),
                        ],
                        repo_root,
                        timeout=120,
                    )
                )
        else:
            gates.append(GateResult("same_machine_benchmarks", "benchmark_baseline.py + compare_benchmarks.py", "UNAVAILABLE", None, 0.0, "Benchmark scripts not present in repo_root."))
    else:
        gates.append(unavail("same_machine_benchmarks", "benchmark_baseline.py + benchmark_harness + compare_benchmarks.py", status="NOT MEASURED"))

    # 11. Windows Inno Setup installer verification
    if skip_windows_installer:
        gates.append(GateResult("windows_installer_check", "ISCC.exe /DAppVersion=2.0.0-alpha.1 installer\\windows.iss", "SKIPPED", None, 0.0, "Skipped via --skip-windows-installer."))
    elif env_info["system"] == "windows" and rust_ready:
        iscc = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Inno Setup 6/ISCC.exe"
        iss_file = target_rust_dir / "installer/windows.iss"
        if iscc.is_file() and iss_file.is_file():
            gates.append(_run_step("windows_installer_check", [str(iscc), "/DAppVersion=2.0.0-alpha.1", str(iss_file)], target_rust_dir, timeout=timeout))
        else:
            gates.append(GateResult("windows_installer_check", "ISCC.exe installer\\windows.iss", "UNAVAILABLE", None, 0.0, "Inno Setup 6 or installer/windows.iss not found."))
    else:
        reason = "Requires Windows + Rust 1.85.1+ (UNVERIFIED in this environment)."
        gates.append(GateResult("windows_installer_check", "ISCC.exe /DAppVersion=2.0.0-alpha.1 installer\\windows.iss", "NOT MEASURED", None, 0.0, reason))

    counts: dict[str, int] = {}
    for g in gates:
        counts[g.status] = counts.get(g.status, 0) + 1
    any_failed = counts.get("FAILED", 0) > 0
    all_passed = counts.get("PASSED", 0) == len(gates) and len(gates) > 0
    overall = "FAILED" if any_failed else ("ALL_GATES_PASSED" if all_passed else "INCOMPLETE_UNVERIFIED")

    return {
        "generated_at_utc": datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "overall_status": overall,
        "summary_counts": counts,
        "environment": env_info,
        "rust_dir": str(target_rust_dir),
        "gates": [asdict(g) for g in gates],
    }


def render_markdown_report(report: dict[str, Any]) -> str:
    env = report["environment"]
    lines = [
        "# Rust 2.x Verification Gate Report",
        "",
        f"- **Generated (UTC):** `{report['generated_at_utc']}`",
        f"- **Overall status:** `{report['overall_status']}`",
        f"- **Branch / Commit:** `{env['branch']}` @ `{env['head_sha']}`",
        f"- **Host:** `{env['os']}` (`{env['arch']}`, CPU: `{env['cpu_model']}`)",
        f"- **Rust toolchain:** `{env['rustc_version'] or 'NOT INSTALLED'}` (MSRV `1.85.1+`: `{env['meets_msrv_1_85_1']}`)",
        f"- **Summary counts:** `{json.dumps(report['summary_counts'], sort_keys=True)}`",
        "",
        "| Gate | Status | Duration (s) | Command | Summary |",
        "|---|---|---:|---|---|",
    ]
    for g in report["gates"]:
        lines.append(
            f"| `{g['name']}` | **{g['status']}** | {g['duration_s']:.3f} | `{g['command']}` | {g['summary']} |"
        )
    lines.append("")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description="Run KRB DOWNLOADER Rust 2.x execution, verification and benchmark gates.")
    parser.add_argument("--repo-root", type=Path, default=ROOT)
    parser.add_argument("--rust-dir", type=Path, default=None)
    parser.add_argument("--dry-run", action="store_true", help="Inspect environment and plan without executing Rust gates.")
    parser.add_argument("--apply-patches", action="store_true", help="Safely apply patches 01..09 on rust-v2-rewrite.")
    parser.add_argument("--skip-benchmarks", action="store_true")
    parser.add_argument("--skip-fuzz", action="store_true")
    parser.add_argument("--skip-windows-installer", action="store_true")
    parser.add_argument("--timeout", type=int, default=600)
    parser.add_argument("--out-json", type=Path, default=None)
    parser.add_argument("--out-md", type=Path, default=None)
    args = parser.parse_args()

    report = run_rust_v2_gates(
        repo_root=args.repo_root,
        rust_dir=args.rust_dir,
        dry_run=args.dry_run,
        apply_patches=args.apply_patches,
        skip_benchmarks=args.skip_benchmarks,
        skip_fuzz=args.skip_fuzz,
        skip_windows_installer=args.skip_windows_installer,
        timeout=args.timeout,
    )
    md = render_markdown_report(report)
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if args.out_md:
        args.out_md.parent.mkdir(parents=True, exist_ok=True)
        args.out_md.write_text(md, encoding="utf-8")
    print(md)
    return 1 if report["overall_status"] == "FAILED" else 0


if __name__ == "__main__":
    raise SystemExit(main())
