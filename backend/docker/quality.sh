#!/bin/sh
set -eu
case "${1:-all}" in
  format) cargo fmt --check ;;
  lint) cargo clippy --all-targets --all-features -- -D warnings ;;
  audit) cargo audit ;;
  deny) cargo deny check ;;
  security) cargo audit && cargo deny check ;;
  test) cargo test --all-targets --all-features ;;
  coverage) cargo llvm-cov --all-features --workspace ;;
  all) cargo fmt --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test --all-targets --all-features ;;
  *) echo "Unknown quality command: $1" >&2; exit 2 ;;
esac
