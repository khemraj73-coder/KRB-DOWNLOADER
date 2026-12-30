# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic verification tests for scripts/verify_rust_patches.py and patches 06-07."""
from __future__ import annotations

import re
import subprocess
import sys
import tomllib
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
    ok = "fn demo<'a>(s: &'a str) -> &'a str { let x = r#\"{\"a\": [1, 2]}\"#; /* { nested } */ s }"
    bad = "fn broken() { let a = [1, 2; }"
    assert verifier.check_balanced_rust_delimiters(Path("ok.rs"), ok) == []
    assert len(verifier.check_balanced_rust_delimiters(Path("bad.rs"), bad)) == 1


def test_msrv_1_85_1_let_chain_detector_flags_rust_1_88_syntax() -> None:
    bad_single = "fn f(x: Option<i32>) { if let Some(v) = x && v > 0 { let _ = v; } }"
    bad_multi = "fn f(x: Option<i32>) {\n    if let Some(v) = x\n        && v > 0\n    { let _ = v; }\n}"
    good_nested = "fn f(x: Option<i32>) { if let Some(v) = x { if v > 0 { let _ = v; } } }"
    assert len(verifier.find_msrv_let_chains(Path("a.rs"), bad_single)) == 1
    assert len(verifier.find_msrv_let_chains(Path("b.rs"), bad_multi)) == 1
    assert verifier.find_msrv_let_chains(Path("c.rs"), good_nested) == []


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


def test_cross_module_verifier_catches_missing_symbols_and_modules(tmp_path: Path) -> None:
    src = tmp_path / "src"
    src.mkdir()
    (src / "lib.rs").write_text("pub mod alpha;\n", encoding="utf-8")
    (src / "alpha.rs").write_text("pub fn existing_fn() {}\n", encoding="utf-8")
    consumer = src / "consumer.rs"
    consumer.write_text(
        """
        use crate::alpha::missing_fn;
        use krb_downloader::ghost::thing;
        fn run() { crate::alpha::GhostType::missing_method(); }
        """,
        encoding="utf-8",
    )
    errs = verifier.verify_cross_module_symbols(tmp_path, [src / "alpha.rs", consumer])
    assert any("missing_fn" in e for e in errs)
    assert any("ghost" in e for e in errs)
    assert any("GhostType::missing_method" in e for e in errs)


def test_cargo_manifest_verifier_catches_banned_features_missing_deps_and_stub_fuzz(
    tmp_path: Path,
) -> None:
    (tmp_path / "Cargo.toml").write_text(
        """
        [package]
        name = "demo"
        version = "0.1.0"
        [dependencies]
        tokio = { version = "1", features = ["macros"] }
        suppaftp = { version = "=8.0.2", default-features = false, features = ["native-tls"] }
        [target.'cfg(windows)'.dependencies]
        windows-sys = { version = "0.59", features = ["Win32_Foundation"] }
        """,
        encoding="utf-8",
    )
    fuzz_dir = tmp_path / "fuzz/fuzz_targets"
    fuzz_dir.mkdir(parents=True)
    (tmp_path / "fuzz/Cargo.toml").write_text('[package]\nname = "f"\n[dependencies]\nurl = "2"\n', encoding="utf-8")
    (fuzz_dir / "url_parser.rs").write_text("fuzz_target!(|d: &[u8]| { let _ = url::Url::parse(\"https://example.test\"); });\n", encoding="utf-8")
    (tmp_path / "deny.toml").write_text(
        """
        [licenses]
        clarify = [{ crate = "ring", expression = "MIT", license-files = [{ path = "LICENSE", hash = 0x1234 }] }]
        [bans]
        deny = [{ name = "openssl-sys" }]
        """,
        encoding="utf-8",
    )
    errs = verifier.verify_cargo_manifests(tmp_path)
    assert any("missing required direct dependencies" in e for e in errs)
    assert any("missing required `sync` feature" in e for e in errs)
    assert any("suppaftp" in e and "rustls-ring" in e for e in errs)
    assert any("Win32_Security_Cryptography" in e for e in errs)
    assert any("fuzz/Cargo.toml missing" in e for e in errs)
    assert any("does not exercise `krb_downloader::`" in e for e in errs)
    assert any("[[licenses.clarify]]" in e for e in errs)
    assert any("deny.toml bans missing" in e for e in errs)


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


def test_patch_07_contains_compile_msrv_cargo_and_security_fixes() -> None:
    p07 = (PATCH_DIR / "07-compile-security-msrv-and-parity-fixes.patch").read_text(encoding="utf-8")
    for required in (
        "pub mod benchmarks;",
        "Win32_Security_Cryptography",
        'features = ["rustls-ring"]',
        "BCryptGenRandom",
        "verify_strict",
        "MirrorList::from_urls",
        "pub fn consume(&mut self, bytes: u64)",
        "pub fn pause(&mut self, id: &str)",
        'String::from("dynamic")',
        "parsed.password().is_some()",
        "krb-downloader-media.exe",
        "krb_downloader::hls::parse_media_playlist",
    ):
        assert required in p07, f"Expected {required} in patch 07"
    added_code = "\n".join(
        line[1:]
        for line in p07.splitlines()
        if line.startswith("+") and not line.startswith("+++") and not line[1:].lstrip().startswith("#")
    )
    assert re.search(r"\bsync-secret-service\b", added_code) is None
    assert "if let " not in "\n".join(
        line for line in added_code.splitlines() if "&&" in line
    )


def test_cargo_additions_toml_uses_verified_pure_rust_features() -> None:
    text = (PATCH_DIR / "cargo-additions-m1-m2.toml").read_text(encoding="utf-8")
    cleaned = "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("#"))
    parsed = tomllib.loads(cleaned)
    deps = parsed["dependencies"]
    assert "egui" in deps
    assert "ed25519-dalek" in deps
    assert "sync-secret-service" not in deps["keyring"]["features"]
    assert "async-secret-service" in deps["keyring"]["features"]
    assert deps["rustls"]["default-features"] is False
    assert "ring" in deps["rustls"]["features"]
    assert "aws_lc_rs" not in deps["rustls"]["features"]


def test_patch_07_default_run_and_benchmark_json_output_present() -> None:
    p07 = (PATCH_DIR / "07-compile-security-msrv-and-parity-fixes.patch").read_text(encoding="utf-8")
    assert 'default-run = "krb-downloader"' in p07
    assert "RUST_BENCH_JSON_BEGIN" in p07
    assert "measure_segmented_resume_overhead" in p07
    assert "measure_single_stream_resume_overhead" in p07
    assert "detect_cpu_model" in p07
    assert "measure_cli_startup" in p07
    assert 'first == "-h" || first == "--help"' in p07


def test_patch_08_enforces_sha_pins_read_only_permissions_and_zero_git_push() -> None:
    p08 = (PATCH_DIR / "08-rust-ci-verification-and-benchmark-gate.patch").read_text(encoding="utf-8")
    added_lines = [
        line[1:]
        for line in p08.splitlines()
        if line.startswith("+") and not line.startswith("+++") and not line[1:].lstrip().startswith("#")
    ]
    added_text = "\n".join(added_lines)
    assert "git push" not in added_text
    assert "bootstrap_lockfile_and_fmt" in added_text
    assert "cargo clippy --locked --all-targets -- -D warnings" in added_text
    assert "cargo test --locked --all-targets" in added_text
    assert "cargo audit --file Cargo.lock" in added_text
    assert "cargo deny --locked --config deny.toml" in added_text
    assert "compare_benchmarks.py" in added_text
    assert "benchmark_harness" in added_text
    assert "--manifest-path fuzz/Cargo.toml" in added_text
    assert "HTTP_PROXY:" in added_text
    sha_ref = re.compile(r"^[^@]+@[0-9a-f]{40}$")
    uses_refs = [
        line.split("uses:", 1)[1].strip().split()[0]
        for line in added_lines
        if "uses:" in line
    ]
    assert uses_refs
    for ref in uses_refs:
        assert sha_ref.match(ref), f"Unpinned action in patch 08: {ref}"


def test_patch_09_and_repo_workflows_directory_pass_verifier() -> None:
    p09 = (PATCH_DIR / "09-sync-workflows-and-rust-ci-hardening.patch").read_text(encoding="utf-8")
    assert "libx11-dev" in p09
    assert "libgl1-mesa-dev" in p09
    assert "HTTP_PROXY:" in p09
    assert verifier.verify_workflow_directory(ROOT / ".github/workflows") == []

