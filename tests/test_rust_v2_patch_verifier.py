# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic verification tests for scripts/verify_rust_patches.py and patch 06."""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATCH_DIR = ROOT / "docs/rust-v2-patches"
SCRIPT = ROOT / "scripts/verify_rust_patches.py"

sys.path.insert(0, str(ROOT / "scripts"))
import verify_rust_patches as verifier  # noqa: E402


def test_verify_rust_patches_cli_passes_on_repo_deliverables() -> None:
    proc = subprocess.run(  # noqa: S603
        [sys.executable, str(SCRIPT)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    assert "PASSED" in proc.stdout


def test_balanced_rust_delimiter_checker_detects_unbalanced_code() -> None:
    ok = 'fn demo<\'a>(s: &\'a str) -> &\'a str { let x = r#"{"a": [1, 2]}"#; /* { nested } */ s }'
    bad = "fn broken() { let a = [1, 2; }"
    assert verifier.check_balanced_rust_delimiters(Path("ok.rs"), ok) == []
    assert len(verifier.check_balanced_rust_delimiters(Path("bad.rs"), bad)) == 1


def test_args_struct_literal_verifier_catches_missing_fields() -> None:
    src = """
    struct Args {
        #[arg(long)]
        url: Option<String>,
        timeout: u64,
    }
    fn main() {
        let _ = Args {
            url: None,
        };
    }
    """
    declared = verifier.extract_struct_fields(src, "Args")
    assert declared == {"url", "timeout"}
    lits = verifier.extract_struct_literal_field_sets(src, "Args")
    assert lits == [{"url"}]
    assert declared - lits[0] == {"timeout"}


def test_patch_06_contains_integration_rustls_benchmarks_and_fuzz() -> None:
    p06 = (PATCH_DIR / "06-integration-bins-benchmarks-and-fuzz.patch").read_text(encoding="utf-8")
    for required in (
        "RustlsFtpStream",
        "TransferKind::Sftp",
        "TransferKind::Dash",
        "MediaOperation::Convert",
        "rollback_legacy_import",
        "lifetime_statistics",
        "LoopbackServer::new",
        "benchmark_harness.rs",
        "fuzz_targets/url_parser.rs",
        "fuzz_targets/hls_and_dash_parser.rs",
        "fuzz_targets/resume_sidecar.rs",
    ):
        assert required in p06, f"Expected {required} in patch 06"
