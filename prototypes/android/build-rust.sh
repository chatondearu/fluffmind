#!/usr/bin/env bash
# Builds the server library for the given Android ABIs into the app (jniLibs).
# Usage: ANDROID_NDK_HOME=<ndk> bash prototypes/android/build-rust.sh arm64-v8a [x86_64]
# Needs the Rust targets (rustup target add aarch64-linux-android x86_64-linux-android) and the
# SPA (pnpm --filter @fluffmind/web run generate).
set -euo pipefail
cd "$(dirname "$0")"

# The server builds without the SPA too: never pack an app with no page.
test -f ../../apps/web/.output/public/200.html || {
  echo "The SPA is not built: pnpm --filter @fluffmind/web run generate" >&2
  exit 1
}
bin="${ANDROID_NDK_HOME:?set it to an Android NDK}/toolchains/llvm/prebuilt/linux-x86_64/bin"

for abi in "$@"; do
  case "$abi" in
    arm64-v8a) target=aarch64-linux-android ;;
    x86_64) target=x86_64-linux-android ;;
    *) echo "Unknown ABI: $abi" >&2; exit 2 ;;
  esac
  # 30: the app's minSdk.
  clang="$bin/${target}30-clang"
  env="${target//-/_}"
  # SQLite and ring are C.
  export "CC_$env=$clang" "AR_$env=$bin/llvm-ar"
  export "CARGO_TARGET_${env^^}_LINKER=$clang"
  # Android 15 devices may use 16 KB memory pages.
  export "CARGO_TARGET_${env^^}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  # Not --locked: the lock names fluffmind-server's version, which each release bumps. Cargo
  # rewrites that line alone; the other versions stay as locked.
  cargo build --release --target "$target" --manifest-path rust/Cargo.toml
  install -D "rust/target/$target/release/libfluffmind_android.so" \
    "app/src/main/jniLibs/$abi/libfluffmind_android.so"
done
