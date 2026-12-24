#!/usr/bin/env bash
# An overview of each film in candidates.tsv, to choose from by eye. The list names each film's
# title and licence on Wikimedia Commons, where its author is credited.
set -euo pipefail
out=$1; work=$(mktemp -d)
while IFS=$'\t' read -r name size sum address _; do
  curl --silent --show-error --fail --location --retry 3 --max-filesize 100000000 \
    --user-agent video-check/1.0 --output "$work/film" "$address" 2>/dev/null || { echo "$name could not be fetched"; continue; }
  [ "$(stat -c %s "$work/film")" = "$size" ] && echo "$sum  $work/film" | sha1sum --check --quiet || { echo "$name is not as listed"; continue; }
  ffprobe -v error -select_streams v:0 -show_entries stream=width,height,avg_frame_rate,nb_read_packets -count_packets \
    -of csv=p=0 "$work/film" > "$out/$name.txt" < /dev/null
  n=$(cut -d, -f4 "$out/$name.txt" | tr -d '\n'); every=$(( n / 40 > 0 ? n / 40 : 1 ))
  ffmpeg -v error -y -i "$work/film" -vf "drawtext=text='%{n}':x=8:y=8:fontsize=64:fontcolor=red,select=not(mod(n\,$every)),scale=380:-2,tile=5x8" \
    -frames:v 1 "$out/$name.jpg" < /dev/null
  echo "$name: overview made"
  sleep 3
done < "$(dirname "$0")/candidates.tsv"
rm -r "$work"
