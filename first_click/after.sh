#!/usr/bin/env bash
# after.sh OUT: overviews of the films in after.tsv, to choose from by eye. No program runs on them.
#
# precisel*, caseof*, whitemag*: old films in the public domain, archive.org.
# commons-5, commons-6: Wikimedia Commons, CC BY-SA 4.0, where their authors are named.
# zenodo-*: Atoui, Lecompte, Belkassem and others, CC BY 4.0, zenodo.org/records/6799391, 6799452 and 6799506.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); out=$1; work=$(mktemp -d)
mkdir -p "$out"
while IFS=$'\t' read -r name size check sum address; do
  curl --silent --show-error --fail --location --retry 3 --max-filesize 100000000 \
    --user-agent video-check/1.0 --output "$work/film" "$address" < /dev/null || { echo "$name could not be fetched"; continue; }
  if [ "$(stat -c %s "$work/film")" != "$size" ] || ! echo "$sum  $work/film" | "$check" --check --quiet; then
    echo "$name is not as listed"; continue
  fi
  facts=$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height,avg_frame_rate,nb_read_packets -count_packets \
    -of csv=p=0 "$work/film" < /dev/null)
  echo "$facts" > "$out/$name.txt"
  n=$(echo "$facts" | cut -d, -f4 | tr -dc 0-9); every=$(( n / 324 > 0 ? n / 324 : 1 ))
  [ "$n" -gt 1500 ] || every=$(( n / 60 > 0 ? n / 60 : 1 ))
  ffmpeg -v error -y -i "$work/film" -vf "drawtext=text='%{n}':x=4:y=4:fontsize=h/9:fontcolor=red:box=1:boxcolor=white,select=not(mod(n\,$every)),scale=200:-2,tile=12x9" \
    -fps_mode passthrough -q:v 3 "$out/$name-%d.jpg" < /dev/null
  echo "$name: $facts, overview made"
  sleep 3
done < "$here/after.tsv"
rm -r "$work"
