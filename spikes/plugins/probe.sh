#!/usr/bin/env bash
# Throwaway: report which toolchains exist on this machine for the plugin spike.
set -u
for c in cargo rustc rustup cargo-component wasm-tools wasmtime go tinygo python3 node npm extism javy jco componentize-py musl-gcc strip; do
  printf '%-16s ' "$c"; command -v "$c" || echo "-"
done
rustc --version 2>/dev/null
rustup show active-toolchain
rustup toolchain list
for t in $(rustup toolchain list | cut -d' ' -f1); do echo "[$t]"; rustup +"$t" target list --installed; done
echo "RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-}"
cargo --list 2>/dev/null | grep -E 'component|wasi' || true
uname -a
nproc
free -m
