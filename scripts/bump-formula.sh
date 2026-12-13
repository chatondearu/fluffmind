#!/usr/bin/env bash
# Point Formula/fluffmind.rb at a published release: rewrites `version` and the three sha256
# values from the release's own archives (hashed here, then cross-checked with its SHA256SUMS).
# Also points the Nix package (nix/fluffmind-desktop.json) at its linux-x64-desktop archive.
#
# Usage: scripts/bump-formula.sh <version>   (e.g. 2.0.0-beta.3, no leading "v")
# Needs: gh (signed in), shasum or sha256sum. Commit the result on a branch and open a PR.
set -euo pipefail

version="${1:-}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
  echo "usage: $0 <version>  (e.g. 2.0.0-beta.3)" >&2
  exit 2
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
formula="$root/Formula/fluffmind.rb"
repo="chatondearu/fluffmind"
nixjson="$root/nix/fluffmind-desktop.json"
# The formula's three, then the Nix package's (sums[3]).
targets=(darwin-arm64 darwin-x64 linux-x64 linux-x64-desktop)

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

patterns=(-p SHA256SUMS)
for t in "${targets[@]}"; do patterns+=(-p "fluffmind-$t.tar.gz"); done
gh release download "v$version" --repo "$repo" -D "$tmp" "${patterns[@]}"

hash() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

# sums[i] is the hash of targets[i] (indexed: macOS ships bash 3.2, no associative arrays).
sums=()
for t in "${targets[@]}"; do
  file="fluffmind-$t.tar.gz"
  sum="$(hash "$tmp/$file")"
  listed="$(awk -v f="$file" '$2 == f { print $1 }' "$tmp/SHA256SUMS")"
  if [[ "$sum" != "$listed" ]]; then
    echo "$file: sha256 $sum does not match SHA256SUMS (${listed:-missing})" >&2
    exit 1
  fi
  sums+=("$sum")
done

# Each sha256 line follows the url line of its archive in the formula.
awk -v ver="$version" -v a="${sums[0]}" -v x="${sums[1]}" -v l="${sums[2]}" '
  /^  version "/ { sub(/"[^"]*"/, "\"" ver "\"") }
  /fluffmind-darwin-arm64\.tar\.gz"/ { want = a }
  /fluffmind-darwin-x64\.tar\.gz"/ { want = x }
  /fluffmind-linux-x64\.tar\.gz"/ { want = l }
  /^ *sha256 "/ && want != "" { sub(/"[0-9a-f]*"/, "\"" want "\""); want = "" }
  { print }
' "$formula" >"$tmp/fluffmind.rb"

# Self-check: the version and every hash landed exactly once.
grep -qx "  version \"$version\"" "$tmp/fluffmind.rb" || { echo "version line not rewritten" >&2; exit 1; }
for i in 0 1 2; do
  [[ "$(grep -c "sha256 \"${sums[$i]}\"" "$tmp/fluffmind.rb")" == 1 ]] || { echo "${targets[$i]} sha256 not rewritten" >&2; exit 1; }
done

cp "$tmp/fluffmind.rb" "$formula"
printf '{\n  "version": "%s",\n  "sha256": "%s"\n}\n' "$version" "${sums[3]}" >"$nixjson"
echo "Formula/fluffmind.rb, nix/fluffmind-desktop.json -> $version"
for i in "${!targets[@]}"; do echo "  ${targets[$i]} ${sums[$i]}"; done
