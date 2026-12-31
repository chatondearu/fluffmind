#!/usr/bin/env bash
# The table of version-code.sh: successive versions get strictly increasing codes.
# Usage: bash android/version-code.test.sh
set -euo pipefail
cd "$(dirname "$0")"

fail() {
  echo "version-code.test: ${1}" >&2
  exit 1
}

# In release order: rc, final, patch, minor, major.
table='
2.0.0-rc.3 2000003
2.0.0-rc.4 2000004
2.0.0 2000099
2.0.1-rc.1 2000101
2.0.1 2000199
2.0.2 2000299
2.0.99 2009999
2.1.0-rc.1 2010001
2.1.0-rc.98 2010098
2.1.0 2010099
2.99.99 2999999
3.0.0-rc.1 3000001
3.0.0 3000099
2099.99.99 2099999999
'
previous=0
while read -r version want; do
  [[ -n $version ]] || continue
  got=$(bash version-code.sh "$version")
  [[ $got == "$want" ]] || fail "$version: $got, not $want"
  ((got > previous)) || fail "$version: $got does not increase from $previous"
  previous=$got
done <<<"$table"

for version in '' 2.1 2.1.0-beta.1 2.1.0-rc 2.1.0-rc.0 2.1.0-rc.99 2.100.0 2.1.100 2100.0.0 2.01.0 v2.1.0 2.1.0+1; do
  if bash version-code.sh "$version" >/dev/null 2>&1; then
    fail "'$version' was accepted"
  fi
done
echo "ok"
