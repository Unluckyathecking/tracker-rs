#!/usr/bin/env bash
# after-count.sh NOTES NAME PROGRAM COMMIT [NAME PROGRAM COMMIT]
#
# Counts the films chosen after the freeze, once for each program. after.json must be the one that was fixed.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); notes=$1; shift
mkdir "$notes"
(cd "$here" && sha256sum --check --quiet after.sum)
clips=$(mktemp -d)
bash "$here/after-fetch.sh" "$clips"
while [ $# -gt 0 ]; do
  echo "== $1"
  bash "$here/count.sh" after "$clips" "$notes/$1" "$2" "$3" 2>> "$notes/log.txt"
  rm -f "$notes/$1"/*.npy
  shift 3
done
