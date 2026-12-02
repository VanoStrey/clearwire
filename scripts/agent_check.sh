#!/usr/bin/env bash
set -eo pipefail

echo "=== [1/3] Cargo Check ==="
cargo check --message-format=short

echo "=== [2/3] Cargo Clippy ==="
cargo clippy --all-targets -- -D warnings

echo "=== [3/3] Unit Tests ==="
cargo test --quiet

echo "=== Verification Passed ==="
