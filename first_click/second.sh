#!/usr/bin/env bash
# second.sh CLIPS: fetch the films that second.json names into a new folder. Sources: drops.py, closeups.sh.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); to=$1
mkdir "$to"
names() { /usr/bin/python3 -c 'import json, sys; print(*(r["name"] for r in json.load(open(sys.argv[1]))), sep="\n")' "$here/second.json"; }
mapfile -t drops < <(names | sed -n 's/^drop-//p')
/usr/bin/python3 "$here/drops.py" fetch "$to" "${drops[@]}"
while IFS=$'\t' read -r name size sum address; do
  names | grep -qx "$name"
  curl --silent --show-error --fail --location --retry 3 --max-filesize 100000000 \
    --user-agent video-check/1.0 --output "$to/$name.mp4" "$address"
  [ "$(stat -c %s "$to/$name.mp4")" = "$size" ]
  echo "$sum  $to/$name.mp4" | md5sum --check --quiet
done < "$here/piq.tsv"
[ "$(find "$to" -name '*.mp4' | wc -l)" = "$(names | wc -l)" ]
echo "$(names | wc -l) films fetched"
