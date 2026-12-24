#!/usr/bin/env bash
# sealed.sh door KEYS                 make a key for this run only, and its open half to send out
# sealed.sh wait KEYS NAME TO         wait for a list locked with that key, and unlock it into TO
# sealed.sh pictures TO OUT           fetch the films that the list names, and make the pictures it asks for
#
# Films of the unseen half must not be named in public before they are counted, so the branch
# only ever holds the locked list. The key stays on the runner and is gone when the run ends.
# Everything that could name a film goes into OUT, which is locked before it is saved.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
case $1 in
door)
  mkdir -p "$2/door"
  openssl req -x509 -newkey rsa:3072 -nodes -subj /CN=run -days 2 -keyout "$2/key.pem" -out "$2/door/run.pem" 2>/dev/null
  ;;
wait)
  for _ in $(seq 60); do
    git -C "$here" fetch --quiet --depth 1 origin first-click
    if git -C "$here" cat-file -e "FETCH_HEAD:first_click/lists/$3.cms" 2>/dev/null; then
      mkdir "$4"
      git -C "$here" show "FETCH_HEAD:first_click/lists/$3.cms" |
        openssl cms -decrypt -binary -inform DER -inkey "$2/key.pem" -recip "$2/door/run.pem" | tar -C "$4" -xf -
      echo "the list is here"
      exit 0
    fi
    sleep 15
  done
  echo "no list came"
  exit 1
  ;;
pictures)
  mkdir -p "$3"
  exec > "$3/log.txt" 2>&1
  clips=$(mktemp -d)
  while IFS=$'\t' read -r name size check sum address; do
    curl --silent --show-error --fail --location --retry 3 --max-filesize 200000000 \
      --user-agent video-check/1.0 --output "$clips/$name.mp4" "$address"
    [ "$(stat -c %s "$clips/$name.mp4")" = "$size" ]
    echo "$sum  $clips/$name.mp4" | "$check" --check --quiet
  done < "$2/films.tsv"
  mapfile -t drops < <(cat "$2/strips.txt" "$2/closeups.txt" | sed -nE 's/^drop-([0-9]{4}).*/\1/p' | sort -u)
  [ ${#drops[@]} = 0 ] || /usr/bin/python3 "$here/drops.py" fetch "$clips" "${drops[@]}"
  mapfile -t strips < <(sed "s|^\([^:]*\)|$clips/\1.mp4|" "$2/strips.txt")
  [ ${#strips[@]} = 0 ] || /usr/bin/python3 "$here/drops.py" strip "$3" "${strips[@]}"
  mkdir "$3/close"
  [ ! -s "$2/closeups.txt" ] || /usr/bin/python3 "$here/closeups.py" "$2/closeups.txt" "$clips" "$3/close"
  ;;
esac
