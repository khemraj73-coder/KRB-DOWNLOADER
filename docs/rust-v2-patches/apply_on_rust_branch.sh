#!/usr/bin/env bash
# Safely apply prepared KRB DOWNLOADER Rust 2.x Milestone 0 patches onto branch `rust-v2-rewrite`.
#
# Usage:
#   ./docs/rust-v2-patches/apply_on_rust_branch.sh            # Dry-run check only (default)
#   ./docs/rust-v2-patches/apply_on_rust_branch.sh --apply    # Apply patches onto rust-v2-rewrite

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

PATCH1="$SCRIPT_DIR/01-harden-rust-workflows.patch"
PATCH2="$SCRIPT_DIR/02-fix-security-and-parity-gaps.patch"
DENY_SRC="$SCRIPT_DIR/cargo-deny.toml"
DENY_DST="rust/deny.toml"

echo "Verifying patch applicability on branch '$CURRENT_BRANCH' @ $(git rev-parse --short HEAD)..."
git apply --check "$PATCH1"
echo "  OK: $(basename "$PATCH1")"
git apply --check "$PATCH2"
echo "  OK: $(basename "$PATCH2")"
echo "  OK: $DENY_SRC -> $DENY_DST"

if [[ "$MODE" == "dry-run" ]]; then
  echo ""
  echo "Dry-run check succeeded. Re-run with --apply to apply these changes onto '$CURRENT_BRANCH'."
  exit 0
fi

git apply "$PATCH1"
git apply "$PATCH2"
cp "$DENY_SRC" "$DENY_DST"

echo ""
echo "Applied successfully onto '$CURRENT_BRANCH'. Next verification steps (requires Rust 1.85.1+):"
echo "  cd rust"
echo "  cargo fmt --all -- --check"
echo "  cargo clippy --locked --all-targets -- -D warnings"
echo "  cargo test --locked --all-targets"
echo "  cargo audit --file Cargo.lock"
echo "  cargo deny --locked --config deny.toml check licenses bans sources"
