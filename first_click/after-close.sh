#!/usr/bin/env bash
# after-close.sh OUT: enlarged pictures of the two films that are left, to mark by hand. No program runs on them.
# Sources: after.sh. after-strips.txt has a line for each strip: film, first frame, last frame.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); out=$1; clips=$(mktemp -d)
mkdir -p "$out/close"
bash "$here/after-fetch.sh" "$clips"
while read -r name first last; do
  ln -s "$clips/$name.mp4" "$clips/$name-$first.mp4"
  /usr/bin/python3 "$here/drops.py" strip "$out" "$clips/$name-$first.mp4:$first-$last"
done < "$here/after-strips.txt"
/usr/bin/python3 "$here/closeups.py" "$here/after-closeups.txt" "$clips" "$out/close"
