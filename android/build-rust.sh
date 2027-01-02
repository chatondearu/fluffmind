#!/usr/bin/env bash
# Builds the server library for the given Android ABIs into the app (jniLibs).
# Usage: ANDROID_NDK_HOME=<ndk> bash android/build-rust.sh arm64-v8a [x86_64]
# Needs the Rust targets (rustup target add aarch64-linux-android x86_64-linux-android) and the
# SPA (pnpm --filter @fluffmind/web run generate), and Node for the licences page.
set -euo pipefail
cd "$(dirname "$0")"

# The server builds without the SPA too: never pack an app with no page.
test -f ../apps/web/.output/public/200.html || {
  echo "The SPA is not built: pnpm --filter @fluffmind/web run generate" >&2
  exit 1
}
ndk="${ANDROID_NDK_HOME:?set it to an Android NDK}"
want="$(sed -n 's/^fluffmind\.ndkVersion=//p' gradle.properties)"
grep -qx "Pkg.Revision = $want" "$ndk/source.properties" || {
  echo "ANDROID_NDK_HOME is not NDK $want (gradle.properties)" >&2
  exit 1
}
bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"

# The licences page (PRD-055 O26), in the SPA the server embeds.
node ../scripts/licences.mjs ../apps/web/.output/public/licences.json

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
  # Devices may use 16 KB memory pages (check-16kb.sh checks the result).
  export "CARGO_TARGET_${env^^}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  # The lock names fluffmind-server's version: RELEASING.md refreshes it with each bump.
  cargo build --locked --release --target "$target" --manifest-path rust/Cargo.toml
  install -D "rust/target/$target/release/libfluffmind_android.so" \
    "app/src/main/jniLibs/$abi/libfluffmind_android.so"
done
