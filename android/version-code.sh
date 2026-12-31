#!/usr/bin/env bash
# The Android versionCode of a release version (PRD-055 O21):
# MAJOR*1000000 + MINOR*10000 + PATCH*100 + n, n = the rc number, or 99 for the final.
# Usage: bash android/version-code.sh <version>
#
# Any other pre-release label is refused: beta.1 and rc.1 would get the same code.
set -euo pipefail

refuse() {
  echo "version-code: ${1}" >&2
  exit 1
}

[[ $# -eq 1 ]] || refuse "usage: version-code.sh <version>"
# No leading zero: bash would read it as octal.
number='(0|[1-9][0-9]*)'
[[ $1 =~ ^$number\.$number\.$number(-rc\.$number)?$ ]] ||
  refuse "'$1' is not X.Y.Z or X.Y.Z-rc.N"
major=${BASH_REMATCH[1]} minor=${BASH_REMATCH[2]} patch=${BASH_REMATCH[3]}
n=${BASH_REMATCH[5]:-99}
if [[ -n ${BASH_REMATCH[4]} ]] && ((n < 1 || n > 98)); then
  refuse "'$1': the rc number must be 1 to 98"
fi
# Above these, two versions would share a code, or pass Play's 2100000000.
((${#major} <= 4 && major <= 2099 && ${#minor} <= 2 && ${#patch} <= 2)) ||
  refuse "'$1': MAJOR must be at most 2099, MINOR and PATCH at most 99"

echo $((major * 1000000 + minor * 10000 + patch * 100 + n))
