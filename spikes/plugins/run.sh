#!/usr/bin/env bash
# Throwaway: build what can be built, run every host on its plugin, print sizes and results.
# Usage: bash spikes/plugins/run.sh   (from the repo root or anywhere)
set -u
cd "$(dirname "$0")"
T=target/release
size() { [ -e "$1" ] && printf '%-48s %10d bytes\n' "$1" "$(stat -c %s "$1")" || printf '%-48s %10s\n' "$1" "missing"; }

has_target() { rustup target list --installed 2>/dev/null | grep -qx "$1"; }

if has_target wasm32-wasip2; then
  cargo build --release --quiet --manifest-path plugin-wasm/Cargo.toml --target wasm32-wasip2
fi
if has_target wasm32-unknown-unknown; then
  cargo build --release --quiet --manifest-path plugin-extism/Cargo.toml --target wasm32-unknown-unknown
fi
cargo build --release --quiet --workspace
cargo build --release --quiet -p host-wasmtime --features full --target-dir target/full
cargo build --release --quiet -p host-extism --features full --target-dir target/full

WASM=plugin-wasm/target/wasm32-wasip2/release/plugin_wasm.wasm
EXT=plugin-extism/target/wasm32-unknown-unknown/release/plugin_extism.wasm

echo "## sizes (release, stripped, lto=thin)"
for b in host-baseline host-wasmtime host-extism host-stdio host-rhai plugin-stdio; do size "$T/$b"; done
size target/full/release/host-wasmtime
size target/full/release/host-extism
size "$WASM"
size "$EXT"
size plugin-js/plugin.mjs
size plugin-rhai/plugin.rhai

echo "## results"
$T/host-baseline
$T/host-rhai plugin-rhai/plugin.rhai
$T/host-stdio $T/plugin-stdio
$T/host-stdio "$(command -v node)" plugin-js/plugin.mjs
[ -e "$WASM" ] && $T/host-wasmtime "$WASM" && target/full/release/host-wasmtime "$WASM"
[ -e "$EXT" ] && $T/host-extism "$EXT" && target/full/release/host-extism "$EXT"

if has_target x86_64-unknown-linux-musl; then
  echo "## musl static"
  for p in host-baseline host-wasmtime host-extism host-rhai; do
    cargo build --release --quiet -p "$p" --target x86_64-unknown-linux-musl && size "target/x86_64-unknown-linux-musl/release/$p"
  done
  [ -e "$WASM" ] && target/x86_64-unknown-linux-musl/release/host-wasmtime "$WASM"
fi
exit 0
