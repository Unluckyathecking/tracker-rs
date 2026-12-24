#!/usr/bin/env bash
# Follow every free clip with the trackers built in the folders A and B, and print the tables:
# follow.sh <clips> <new folder for results>
# Nothing is printed until everything has been worked out. If a part fails, its messages are.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
clips=$1 out=$2
mkdir "$out" "$out/notes" "$out/names"
python3 -I "$here/outlines.py" "$clips" "$out/notes" > /dev/null
python3 -I "$here/score.py" names free "$out/names" "$out/notes"
for version in A B; do
  mkdir "$out/$version"
  for part in 0 1 2 3; do
    for how in plain student; do
      "$version/target/release/examples/real_clips" "$clips" "$out/$version/$part-$how" "$out/names/free-$part" "$how" || exit 1
    done > /dev/null 2> "$out/$version-$part.txt" &
    waiting[part]=$!
  done
  for part in 0 1 2 3; do
    wait "${waiting[part]}" || { echo "Part $part of $version failed."; cat "$out/$version-$part.txt"; exit 1; }
    find "$out/$version/$part-plain" "$out/$version/$part-student" \( -name '*.csv' -o -name '*-said.txt' \) -exec cp {} "$out/$version/" \;
  done
done
{
  for version in A B; do
    python3 -I "$here/score.py" table free "$out/$version" "$out/notes" "$(git -C "$version" rev-parse HEAD)"
  done
  python3 -I "$here/warned.py" "$out/A" "$out/B" "$out/notes"
} > "$out/table.txt"
sed 's/^/SCORE /' "$out/table.txt"
