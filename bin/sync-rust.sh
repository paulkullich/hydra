#!/usr/bin/env bash
# Python seed -> generated Rust target. All execution after generation is native.
set -euo pipefail
cd "$(dirname "$0")/.."
ulimit -s 65520
export RUST_MIN_STACK=67108864
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/heads/rust/target/bootstrap}"
export TMPDIR="$PWD/heads/rust/target/tmp"
mkdir -p "$TMPDIR"
exec "${PYTHON:-python3}" -B heads/rust/bin/verify.py "$@"
