#!/usr/bin/env bash
# after-fetch.sh CLIPS: the two films chosen after the freeze, with their listed sizes and checksums.
#
# golf:       "A Case of Spring Fever" (1940), Jam Handy Organization, public domain, archive.org/details/CaseofSp1940.
# projectile: Atoui, Lecompte, Belkassem and Moumen, CC BY 4.0, zenodo.org/records/6799452.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
while IFS=$'\t' read -r name size check sum address; do
  case $name in CaseofSp1940) to=golf ;; zenodo-6799452-10) to=projectile ;; *) continue ;; esac
  curl --silent --show-error --fail --location --retry 3 --max-filesize 100000000 \
    --user-agent video-check/1.0 --output "$1/$to.mp4" "$address" < /dev/null
  [ "$(stat -c %s "$1/$to.mp4")" = "$size" ]
  echo "$sum  $1/$to.mp4" | "$check" --check --quiet
  echo "$to is here, with the size and checksum listed"
done < "$here/after.tsv"
