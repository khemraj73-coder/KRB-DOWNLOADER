# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic tests for scripts/compare_benchmarks.py."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/compare_benchmarks.py"

sys.path.insert(0, str(ROOT / "scripts"))
import compare_benchmarks as cmp  # noqa: E402


SAMPLE_PY = {
    "machine": {"os": "Linux-6.1-x86_64", "cpu_model": "Intel Xeon", "cpu_count": 2},
    "startup": {"median_ms": 78.75, "cli_version_peak_rss_mib": 30.97},
    "idle_memory": {"python_rss_mib_after_headless_imports": 33.87},
    "loopback_throughput": {
        "raw_1mib_loopback_mib_per_s": 306.18,
        "single_stream_8mib_mib_per_s": 92.71,
        "segmented_8x_8mib_mib_per_s": 99.75,
    },
    "resume_overhead": {
        "single_stream_resume": {"extra_overhead_bytes": 0},
        "segmented_8x_resume": {"extra_overhead_bytes": 0},
    },
    "queue_responsiveness": {
        "enqueue_50_ms": 0.395,
        "claim_8_ms": 0.054,
        "pause_requeue_cancel_ms": 0.097,
    },
}


def test_missing_rust_report_emits_not_measured_never_fabricates() -> None:
    result = cmp.build_comparison(SAMPLE_PY, None)
    assert result["python_measured"] is True
    assert result["rust_measured"] is False
    assert result["warnings"] == []
    for row in result["rows"]:
        assert row["rust_value"] is None
        assert "NOT MEASURED" in row["rust_vs_python"] or "NOT MEASURED" in row["status"]
    md = cmp.render_markdown(result)
    assert "NOT MEASURED" in md
    assert "78.750 ms" in md
    assert "30.97 MiB" in md


def test_full_same_machine_rust_and_python_comparison_computes_ratios_and_targets() -> None:
    sample_rs = {
        "machine": {"os": "Linux-6.1-x86_64", "cpu_model": "Intel Xeon", "cpu_count": 2},
        "startup": {"median_ms": 12.5, "cli_version_peak_rss_mib": 8.2},
        "loopback_throughput": {
            "raw_1mib_loopback_mib_per_s": 310.0,
            "single_stream_8mib_mib_per_s": 240.0,
            "segmented_8x_8mib_mib_per_s": 275.0,
        },
        "resume_overhead": {
            "single_stream_resume": {"extra_overhead_bytes": 0},
            "segmented_8x_resume": {"extra_overhead_bytes": 0},
        },
        "queue_responsiveness": {
            "enqueue_50_ms": 0.05,
            "claim_8_ms": 0.01,
            "pause_requeue_cancel_ms": 0.02,
        },
    }
    result = cmp.build_comparison(SAMPLE_PY, sample_rs)
    assert result["rust_measured"] is True
    assert result["warnings"] == []
    by_metric = {row["metric"]: row for row in result["rows"]}
    startup_row = by_metric["CLI `--version` startup latency (median of 7 runs)"]
    assert startup_row["status"] == "Rust PASS"
    assert "Python/Rust" in startup_row["rust_vs_python"]
    seg8_row = by_metric["Loopback HTTP 8 MiB 8-segment parallel (`segments=8`)"]
    assert seg8_row["rust_value"] == 275.0
    assert "Rust/Python" in seg8_row["rust_vs_python"]


def test_mismatched_machines_emit_explicit_warning_and_cli_roundtrip(tmp_path: Path) -> None:
    py_file = tmp_path / "py.json"
    rs_file = tmp_path / "rs.json"
    out_json = tmp_path / "out.json"
    out_md = tmp_path / "out.md"
    py_file.write_text(json.dumps(SAMPLE_PY), encoding="utf-8")
    rs_file.write_text(
        json.dumps(
            {
                "machine": {"os": "Windows-11-x86_64", "cpu_model": "AMD Ryzen"},
                "startup": {"median_ms": 450.0},
            }
        ),
        encoding="utf-8",
    )
    proc = subprocess.run(  # noqa: S603
        [
            sys.executable,
            str(SCRIPT),
            "--python-json",
            str(py_file),
            "--rust-json",
            str(rs_file),
            "--out-json",
            str(out_json),
            "--out-md",
            str(out_md),
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    data = json.loads(out_json.read_text(encoding="utf-8"))
    assert len(data["warnings"]) == 1
    assert "Machine mismatch" in data["warnings"][0]
    assert "Rust MISS" in out_md.read_text(encoding="utf-8")


def test_os_family_normalization_prevents_false_linux_mismatch_and_flags_cpu_mismatch() -> None:
    rs_same_linux = {
        "machine": {"os": "linux", "cpu_model": "Intel Xeon", "arch": "x86_64"},
        "resume_overhead": {
            "single_stream_resume": {"extra_overhead_bytes": 4096},
            "segmented_8x_resume": {"extra_overhead_bytes": 0},
        },
    }
    res = cmp.build_comparison(SAMPLE_PY, rs_same_linux)
    assert res["warnings"] == []
    by_metric = {row["metric"]: row for row in res["rows"]}
    single_res = by_metric["Resume overhead — single-stream 8 MiB resumed from 2 MiB (extra bytes)"]
    assert single_res["status"] == "Rust MISS"
    assert "4096 extra bytes" in single_res["rust_vs_python"]

    rs_diff_cpu = {
        "machine": {"os": "linux", "cpu_model": "AMD EPYC", "arch": "x86_64"},
    }
    res_diff = cmp.build_comparison(SAMPLE_PY, rs_diff_cpu)
    assert len(res_diff["warnings"]) == 1
    assert "Machine mismatch" in res_diff["warnings"][0]
