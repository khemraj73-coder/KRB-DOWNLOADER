#!/usr/bin/env bash
# Safely apply ALL prepared KRB DOWNLOADER Rust 2.x patches (Milestones 0-4 + compile/MSRV/security fixes)
# onto branch `rust-v2-rewrite`.
#
# Usage:
#   ./docs/rust-v2-patches/apply_all_on_rust_branch.sh            # Dry-run check only (default)
#   ./docs/rust-v2-patches/apply_all_on_rust_branch.sh --apply    # Apply patches 01..07 + cargo-deny.toml

set -euo pipefail

MODE="dry-run"
if [[ "${1:-}" == "--apply" ]]; then
  MODE="apply"
elif [[ -n "${1:-}" && "${1:-}" != "--dry-run" ]]; then
  echo "Usage: $0 [--dry-run|--apply]" >&2
  exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(git rev-parse --show-toplevel)"
cd "$REPO_ROOT"

CURRENT_BRANCH="$(git branch --show-current)"
if [[ "$CURRENT_BRANCH" != "rust-v2-rewrite" ]]; then
  echo "ERROR: Refusing to run on branch '$CURRENT_BRANCH'." >&2
  echo "This script may ONLY be run after explicitly checking out 'rust-v2-rewrite'." >&2
  echo "Never run this on 'main' or an unrelated branch." >&2
  exit 1
fi

if [[ -n "$(git status --porcelain)" ]]; then
  echo "ERROR: Working tree is not clean. Commit or stash changes first." >&2
  exit 1
fi

PATCHES=(
  "$SCRIPT_DIR/01-harden-rust-workflows.patch"
  "$SCRIPT_DIR/02-fix-security-and-parity-gaps.patch"
  "$SCRIPT_DIR/03-milestone1-engine-and-parity.patch"
  "$SCRIPT_DIR/04-milestone2-protocols-and-media.patch"
  "$SCRIPT_DIR/05-milestone3-power-tools-ux-reliability.patch"
  "$SCRIPT_DIR/06-integration-bins-benchmarks-and-fuzz.patch"
  "$SCRIPT_DIR/07-compile-security-msrv-and-parity-fixes.patch"
)
DENY_SRC="$SCRIPT_DIR/cargo-deny.toml"
DENY_DST="rust/deny.toml"
ADDITIONS="$SCRIPT_DIR/cargo-additions-m1-m2.toml"

echo "Verifying sequential patch applicability on branch '$CURRENT_BRANCH' @ $(git rev-parse --short HEAD)..."
for p in "${PATCHES[@]}"; do
  git apply --check "$p"
  echo "  OK: $(basename "$p")"
done
echo "  OK: $(basename "$DENY_SRC") -> $DENY_DST"
echo "  OK: rust/Cargo.toml dependencies (including pure-Rust keyring/rustls/suppaftp/tokio-sync/windows-sys) are applied by patch 07."
echo "  REF: $(basename "$ADDITIONS")"

if [[ "$MODE" == "dry-run" ]]; then
  echo ""
  echo "Dry-run check succeeded for all 7 patches (Milestones 0-4 + compile/security/MSRV fixes). Re-run with --apply to apply onto '$CURRENT_BRANCH'."
  exit 0
fi

for p in "${PATCHES[@]}"; do
  git apply "$p"
done
cp "$DENY_SRC" "$DENY_DST"

echo ""
echo "Applied all 7 patches and rust/deny.toml successfully onto '$CURRENT_BRANCH'. Next verification steps (requires Rust 1.85.1+):"
echo "  1. cd rust && cargo generate-lockfile && cargo fmt --all -- --check"
echo "  2. cargo clippy --locked --all-targets -- -D warnings"
echo "  3. cargo test --locked --all-targets"
echo "  4. cargo audit --file Cargo.lock"
echo "  5. cargo deny --locked --config deny.toml check licenses bans sources"
