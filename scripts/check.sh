#!/usr/bin/env bash
# All checks before a merge, in the same order as CI; stops at the first failure.
# Usage: bash scripts/check.sh
set -euo pipefail
cd "$(dirname "$0")/.."

PY="${PYTHON:-}"
if [ -z "$PY" ]; then
  if command -v python3 >/dev/null 2>&1; then PY=python3; else PY=python; fi
fi

step() { printf '\n==> %s\n' "$*"; }

step "cargo fmt --all --check"
cargo fmt --all --check
step "cargo clippy --workspace --all-targets --locked -- -D warnings"
cargo clippy --workspace --all-targets --locked -- -D warnings
step "cargo test --workspace --locked"
cargo test --workspace --locked
step "gen_decisions.py --check"
"$PY" scripts/gen_decisions.py --check
step "check_code_map.py"
"$PY" scripts/check_code_map.py
step "check_i18n.py"
"$PY" -I scripts/check_i18n.py

printf '\nall checks passed\n'
