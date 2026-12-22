#!/usr/bin/env bash
# Builds the browser version into ./dist, ready for GitHub Pages.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --locked -p babygame --target wasm32-unknown-unknown

rm -rf dist
mkdir -p dist
cp target/wasm32-unknown-unknown/release/babygame.wasm dist/
cp web/* dist/
# Pages must not run the files through Jekyll.
touch dist/.nojekyll

# gl.js must match the miniquad version the wasm was built with, so take it
# from the exact crate in Cargo.lock instead of a copy that can drift.
miniquad_dir=$(cargo metadata --format-version 1 --locked \
  | jq -r '.packages[] | select(.name == "miniquad") | .manifest_path' \
  | xargs dirname)
cp "$miniquad_dir/js/gl.js" dist/

if command -v wasm-opt >/dev/null; then
  wasm-opt -Os dist/babygame.wasm -o dist/babygame.wasm
else
  echo "wasm-opt not found: skipping (the build works, it is just larger)"
fi

ls -l dist
