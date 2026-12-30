#!/usr/bin/env bash
# Fails unless every native library has 16 KB-aligned load segments and, for an APK, the package
# passes `zipalign -c -P 16`.
# Usage: READELF=<llvm-readelf> ZIPALIGN=<zipalign> bash android/check-16kb.sh <apk | .so>...
set -euo pipefail
readelf="${READELF:-readelf}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

check_so() { # <file> <name shown>
  local aligns align
  aligns="$("$readelf" -lW "$1" | awk '$1 == "LOAD" { print $NF }')"
  [[ -n "$aligns" ]] || { echo "$2: no load segment read" >&2; exit 1; }
  for align in $aligns; do
    ((align >= 0x4000)) || { echo "$2: not 16 KB aligned (segment alignment $align)" >&2; exit 1; }
  done
  echo "$2: 16 KB aligned"
}

for file in "$@"; do
  if [[ "$file" == *.so ]]; then
    check_so "$file" "$file"
    continue
  fi
  out="$tmp/$(basename "$file")"
  unzip -q "$file" 'lib/*' -d "$out"
  libs=("$out"/lib/*/*.so)
  for so in "${libs[@]}"; do check_so "$so" "$file: ${so#"$out"/}"; done
  "${ZIPALIGN:?set it to zipalign (build-tools 35 or later)}" -c -P 16 4 "$file" ||
    { echo "$file: zipalign -P 16 refuses it" >&2; exit 1; }
  echo "$file: zipalign ok"
done
