#!/usr/bin/env bash
# Each free drop, real and with one cause at a time: drops.sh <clips> <notes> <films> <out>
# PLAIN is the tracker as it is and TELLING the one of helped.py.
set -euo pipefail
clips=$1 notes=$2 films=$3 out=$4
here=$(cd "$(dirname "$0")" && pwd)
one() { # folder of clips, label, name
  local at="$out/$2/$3"
  mkdir -p "$at"
  for trial in "$3" "$3-sized"; do
    echo "$trial" > "$at/$trial.names"
    "$PLAIN" "$1" "$at/plain-$trial" "$at/$trial.names" > "$at/$trial.txt" 2>&1 || echo "LAB $2 $trial failed"
  done
  python3 -I "$here/truth.py" "$at/plain-$3-sized/$3-sized.csv" "$3" "$notes" > "$at/truth.txt"
  for trial in "$3" "$3-sized"; do
    TRUTH="$at/truth.txt" "$TELLING" "$1" "$at/told-$trial" "$at/$trial.names" > "$at/$trial-told.txt" 2>&1 || echo "LAB $2 $trial failed"
  done
}
for name in a-slr-{02,03,04,07,09,10} a-phone-{02,03,05,07,09,10}; do
  one "$clips" real "$name"
  for film in copy still smeared stretched both; do one "$films/$film" "$film" "$name"; done
done
# Numbers only are kept.
find "$out" -type f ! -name '*.txt' ! -name '*.csv' -delete
