#!/usr/bin/env bash
# Every check CI runs, in the same order. CI calls this script and nothing
# else, so a green run here means a green run there.
#
#   ./scripts/check.sh                       # everything
#   BABYGAME_SEEDS=20000 ./scripts/check.sh  # more simulation seeds
set -euo pipefail
cd "$(dirname "$0")/.."

seeds="${BABYGAME_SEEDS:-2000}"

step() {
  printf '\n\033[1m==> %s\033[0m\n' "$1"
}

if ! command -v wasmtime >/dev/null; then
  echo "error: wasmtime is required to run the tests as WebAssembly" >&2
  echo "       install it with: brew install wasmtime" >&2
  exit 1
fi

step "assets are reproducible from crates/assets"
cargo run --locked --release -q -p babygame-assets -- --check

step "format"
cargo fmt --all --check

step "clippy (native)"
cargo clippy --locked --workspace --all-targets -- -D warnings

step "clippy (wasm32-unknown-unknown, the browser build)"
cargo clippy --locked -p babygame --target wasm32-unknown-unknown -- -D warnings

step "tests (native)"
cargo test --locked --workspace

step "simulation, $seeds seeds (native, release)"
BABYGAME_SEEDS="$seeds" cargo test --locked --release -p babygame-core --test simulation

step "tests (wasm32-wasip1 under wasmtime: same golden hashes as native)"
cargo test --locked -p babygame-core --target wasm32-wasip1

step "all checks passed"
