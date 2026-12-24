#!/usr/bin/env bash
# held-back.sh LIST NOTES [NAME PROGRAM COMMIT]...
#
# Fetches the held-back films and makes their clicks. With programs, each one answers every
# click once, and the totals are printed. Without any, no program sees a film: that is how the
# way there is tried out. LIST is unlocked by locked.sh and must be the one that was fixed.
# What could name a film goes into NOTES, which is locked before it is saved.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); list=$1 notes=$2; shift 2
mkdir "$notes"
trap 'echo "stopped early; the reason is in the locked notes"' ERR
(cd "$list" && sha256sum --check --quiet) >> "$notes/log.txt" 2>&1 <<'SUMS'
d407166c8ec6de4539ca1b58cf05020d4e4f533d21f0620d1b7cdc3a8c190855  second.json
e69f55dde40f854bc846329c7c6d7e343ddfbb305e37c286de24745ca507db05  second-addition.json
52067ed5db3f29b266aedff08d66c8db11ecea50d0331dd8404c7a421dfbb023  second-addition.tsv
6885c9f0d1a90319e771b2b477793d15a5eaa01fd0b9b21b97cc256592e6fa44  second-public.json
SUMS
cp "$list"/second* "$here/"
clips=$(mktemp -d)/clips
bash "$here/second.sh" "$clips" >> "$notes/log.txt" 2>&1
echo "the films are here, with the sizes and checksums that were listed"
if [ $# = 0 ]; then
  mkdir "$notes/clicks"
  /usr/bin/python3 "$here/count.py" clicks second "$clips" "$notes/clicks" 2>> "$notes/log.txt"
fi
while [ $# -gt 0 ]; do
  echo "== $1"
  bash "$here/count.sh" second "$clips" "$notes/$1" "$2" "$3" 2>> "$notes/log.txt"
  rm -f "$notes/$1"/*.npy
  shift 3
done
