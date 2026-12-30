#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Compare measured Python 0.2.0 baseline JSON against measured Rust 2.x benchmark JSON.

Honesty invariant:
- Never estimates, extrapolates, or fabricates Rust benchmark values.
- Any missing or null Rust metric is reported explicitly as `NOT MEASURED`.
- Warns whenever Python and Rust JSON inputs were measured on different machines.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any


def _fmt_num(value: float | int | None, unit: str = "", decimals: int = 2) -> str:
    if value is None:
        return "NOT MEASURED"
    if isinstance(value, int):
        return f"{value} {unit}".strip()
    return f"{value:.{decimals}f} {unit}".strip()


def _ratio_str(
    py_val: float | int | None,
    rs_val: float | int | None,
    higher_is_better: bool,
) -> str:
    if py_val is None or rs_val is None or py_val <= 0 or rs_val <= 0:
        return "NOT MEASURED"
    if higher_is_better:
        ratio = float(rs_val) / float(py_val)
        return f"{ratio:.2f}x (Rust/Python)"
    ratio = float(py_val) / float(rs_val)
    return f"{ratio:.2f}x (Python/Rust)"


def _target_status(
    rs_val: float | int | None,
    py_val: float | int | None,
    predicate_rs: Any,
    predicate_py: Any,
) -> str:
    if rs_val is None:
        return "Rust NOT MEASURED" + (
            " (Python meets target)" if py_val is not None and predicate_py(py_val) else ""
        )
    return "Rust PASS" if predicate_rs(rs_val) else "Rust MISS"


def _normalize_os_family(raw_os: Any) -> str:
    text = str(raw_os or "").strip().lower()
    if not text:
        return ""
    if text.startswith("linux"):
        return "linux"
    if text.startswith("windows") or text.startswith("win32") or text.startswith("cygwin"):
        return "windows"
    if text.startswith("darwin") or text.startswith("macos"):
        return "macos"
    return text


def _normalize_cpu_model(raw_cpu: Any) -> str:
    return " ".join(str(raw_cpu or "").split()).lower()


def build_comparison(
    python_report: dict[str, Any],
    rust_report: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Build structured Python-vs-Rust comparison dictionary from measured JSON inputs."""
    warnings: list[str] = []
    py_machine = python_report.get("machine") or {}
    rs_machine = (rust_report or {}).get("machine") or {}
    if rust_report is not None and py_machine and rs_machine:
        py_os = _normalize_os_family(py_machine.get("os"))
        rs_os = _normalize_os_family(rs_machine.get("os"))
        py_cpu = _normalize_cpu_model(py_machine.get("cpu_model"))
        rs_cpu = _normalize_cpu_model(rs_machine.get("cpu_model"))
        os_mismatch = bool(py_os and rs_os and py_os != rs_os)
        cpu_mismatch = bool(py_cpu and rs_cpu and py_cpu != rs_cpu)
        if os_mismatch or cpu_mismatch:
            warnings.append(
                "Machine mismatch detected between Python and Rust benchmark JSON inputs; "
                "fair comparison requires running both suites on the exact same machine."
            )

    py_startup = python_report.get("startup") or {}
    py_idle = python_report.get("idle_memory") or {}
    py_loop = python_report.get("loopback_throughput") or {}
    py_res = python_report.get("resume_overhead") or {}
    py_res_single = py_res.get("single_stream_resume") or {}
    py_res_seg8 = py_res.get("segmented_8x_resume") or {}
    py_queue = python_report.get("queue_responsiveness") or {}

    rs = rust_report or {}
    rs_startup = rs.get("startup") or {}
    rs_idle = rs.get("idle_memory") or {}
    rs_loop = rs.get("loopback_throughput") or {}
    rs_res = rs.get("resume_overhead") or {}
    rs_res_single = rs_res.get("single_stream_resume") or {}
    rs_res_seg8 = rs_res.get("segmented_8x_resume") or {}
    rs_queue = rs.get("queue_responsiveness") or {}

    py_startup_ms = py_startup.get("median_ms")
    rs_startup_ms = rs_startup.get("median_ms")

    py_cli_rss = py_startup.get("cli_version_peak_rss_mib") or py_idle.get("idle_rss_mib")
    rs_cli_rss = rs_startup.get("cli_version_peak_rss_mib") or rs_idle.get("idle_rss_mib")

    py_raw_1mib = py_loop.get("raw_1mib_loopback_mib_per_s")
    rs_raw_1mib = rs_loop.get("raw_1mib_loopback_mib_per_s")

    py_single_mib_s = py_loop.get("single_stream_8mib_mib_per_s")
    rs_single_mib_s = rs_loop.get("single_stream_8mib_mib_per_s")

    py_seg8_mib_s = py_loop.get("segmented_8x_8mib_mib_per_s")
    rs_seg8_mib_s = rs_loop.get("segmented_8x_8mib_mib_per_s")

    py_res_single_extra = py_res_single.get("extra_overhead_bytes")
    rs_res_single_extra = rs_res_single.get("extra_overhead_bytes")

    py_res_seg8_extra = py_res_seg8.get("extra_overhead_bytes")
    rs_res_seg8_extra = rs_res_seg8.get("extra_overhead_bytes")

    py_enq50 = py_queue.get("enqueue_50_ms")
    rs_enq50 = rs_queue.get("enqueue_50_ms")

    py_claim8 = py_queue.get("claim_8_ms")
    rs_claim8 = rs_queue.get("claim_8_ms")

    py_ctrl = py_queue.get("pause_requeue_cancel_ms")
    rs_ctrl = rs_queue.get("pause_requeue_cancel_ms") or rs_queue.get("lifecycle_8_ms")

    rows = [
        {
            "metric": "CLI `--version` startup latency (median of 7 runs)",
            "target": "< 300 ms",
            "python_value": py_startup_ms,
            "rust_value": rs_startup_ms,
            "unit": "ms",
            "rust_vs_python": _ratio_str(py_startup_ms, rs_startup_ms, higher_is_better=False),
            "status": _target_status(
                rs_startup_ms, py_startup_ms, lambda v: v < 300.0, lambda v: v < 300.0
            ),
        },
        {
            "metric": "Idle / CLI `--version` peak RSS",
            "target": "< 60 MiB",
            "python_value": py_cli_rss,
            "rust_value": rs_cli_rss,
            "unit": "MiB",
            "rust_vs_python": _ratio_str(py_cli_rss, rs_cli_rss, higher_is_better=False),
            "status": _target_status(
                rs_cli_rss, py_cli_rss, lambda v: v < 60.0, lambda v: v < 60.0
            ),
        },
        {
            "metric": "Loopback HTTP raw 1 MiB reference",
            "target": "Reference line rate",
            "python_value": py_raw_1mib,
            "rust_value": rs_raw_1mib,
            "unit": "MiB/s",
            "rust_vs_python": _ratio_str(py_raw_1mib, rs_raw_1mib, higher_is_better=True),
            "status": "MEASURED" if rs_raw_1mib is not None else "Rust NOT MEASURED",
        },
        {
            "metric": "Loopback HTTP 8 MiB single-stream (`segments=1`)",
            "target": "High local throughput",
            "python_value": py_single_mib_s,
            "rust_value": rs_single_mib_s,
            "unit": "MiB/s",
            "rust_vs_python": _ratio_str(py_single_mib_s, rs_single_mib_s, higher_is_better=True),
            "status": "MEASURED" if rs_single_mib_s is not None else "Rust NOT MEASURED",
        },
        {
            "metric": "Loopback HTTP 8 MiB 8-segment parallel (`segments=8`)",
            "target": ">= 95% of single/ref line rate",
            "python_value": py_seg8_mib_s,
            "rust_value": rs_seg8_mib_s,
            "unit": "MiB/s",
            "rust_vs_python": _ratio_str(py_seg8_mib_s, rs_seg8_mib_s, higher_is_better=True),
            "status": "MEASURED" if rs_seg8_mib_s is not None else "Rust NOT MEASURED",
        },
        {
            "metric": "Resume overhead — single-stream 8 MiB resumed from 2 MiB (extra bytes)",
            "target": "0 extra bytes (< 1 segment)",
            "python_value": py_res_single_extra,
            "rust_value": rs_res_single_extra,
            "unit": "bytes",
            "rust_vs_python": (
                "NOT MEASURED"
                if rs_res_single_extra is None
                else ("Exact zero-overhead" if rs_res_single_extra == 0 else f"{rs_res_single_extra} extra bytes")
            ),
            "status": _target_status(
                rs_res_single_extra,
                py_res_single_extra,
                lambda v: v == 0,
                lambda v: v == 0,
            ),
        },
        {
            "metric": "Resume overhead — 8-segment 8 MiB resumed with 4/8 completed (extra bytes)",
            "target": "0 extra bytes (< 1 segment)",
            "python_value": py_res_seg8_extra,
            "rust_value": rs_res_seg8_extra,
            "unit": "bytes",
            "rust_vs_python": (
                "NOT MEASURED"
                if rs_res_seg8_extra is None
                else ("Exact zero-overhead" if rs_res_seg8_extra == 0 else f"{rs_res_seg8_extra} extra bytes")
            ),
            "status": _target_status(
                rs_res_seg8_extra,
                py_res_seg8_extra,
                lambda v: v == 0,
                lambda v: v == 0,
            ),
        },
        {
            "metric": "Queue responsiveness — enqueue 50 items",
            "target": "Responsive queue/UI",
            "python_value": py_enq50,
            "rust_value": rs_enq50,
            "unit": "ms",
            "rust_vs_python": _ratio_str(py_enq50, rs_enq50, higher_is_better=False),
            "status": "MEASURED" if rs_enq50 is not None else "Rust NOT MEASURED",
        },
        {
            "metric": "Queue responsiveness — claim 8 concurrent items",
            "target": "Responsive queue/UI",
            "python_value": py_claim8,
            "rust_value": rs_claim8,
            "unit": "ms",
            "rust_vs_python": _ratio_str(py_claim8, rs_claim8, higher_is_better=False),
            "status": "MEASURED" if rs_claim8 is not None else "Rust NOT MEASURED",
        },
        {
            "metric": "Queue responsiveness — pause / resume / cancel",
            "target": "Responsive queue/UI",
            "python_value": py_ctrl,
            "rust_value": rs_ctrl,
            "unit": "ms",
            "rust_vs_python": _ratio_str(py_ctrl, rs_ctrl, higher_is_better=False),
            "status": "MEASURED" if rs_ctrl is not None else "Rust NOT MEASURED",
        },
    ]

    return {
        "python_measured": True,
        "rust_measured": rust_report is not None,
        "warnings": warnings,
        "python_machine": py_machine,
        "rust_machine": rs_machine if rust_report is not None else None,
        "rows": rows,
    }


def render_markdown(comparison: dict[str, Any]) -> str:
    lines: list[str] = [
        "# KRB DOWNLOADER — Measured Python vs Rust Benchmark Comparison",
        "",
    ]
    if not comparison["rust_measured"]:
        lines.append(
            "Status: **Python `0.2.0` measured; Rust `2.x` NOT MEASURED (no measured Rust JSON supplied).**"
        )
    else:
        lines.append(
            "Status: **Both Python `0.2.0` and Rust `2.x` measured from supplied JSON reports.**"
        )
    lines.append("")
    for warning in comparison.get("warnings") or []:
        lines.append(f"> **Warning:** {warning}")
        lines.append("")

    lines.append(
        "| Metric | Target | Python `0.2.0` Measured | Rust `2.x` Measured | Ratio | Target Status |"
    )
    lines.append("|---|---|---|---|---|---|")
    for row in comparison["rows"]:
        py_s = _fmt_num(row["python_value"], row["unit"], 3 if row["unit"] == "ms" else 2)
        rs_s = _fmt_num(row["rust_value"], row["unit"], 3 if row["unit"] == "ms" else 2)
        lines.append(
            f"| {row['metric']} | {row['target']} | {py_s} | {rs_s} | {row['rust_vs_python']} | {row['status']} |"
        )
    lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Compare measured Python baseline JSON against measured Rust benchmark JSON."
    )
    parser.add_argument("--python-json", type=Path, required=True, help="Path to Python baseline JSON.")
    parser.add_argument("--rust-json", type=Path, default=None, help="Path to Rust benchmark JSON (optional).")
    parser.add_argument("--out-json", type=Path, default=None, help="Optional output path for comparison JSON.")
    parser.add_argument("--out-md", type=Path, default=None, help="Optional output path for Markdown table.")
    args = parser.parse_args(argv)

    python_report = json.loads(args.python_json.read_text(encoding="utf-8"))
    rust_report: dict[str, Any] | None = None
    if args.rust_json is not None:
        rust_report = json.loads(args.rust_json.read_text(encoding="utf-8"))

    comparison = build_comparison(python_report, rust_report)
    md = render_markdown(comparison)
    if args.out_json is not None:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(comparison, indent=2) + "\n", encoding="utf-8")
    if args.out_md is not None:
        args.out_md.parent.mkdir(parents=True, exist_ok=True)
        args.out_md.write_text(md, encoding="utf-8")
    if args.out_json is None and args.out_md is None:
        print(md)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
