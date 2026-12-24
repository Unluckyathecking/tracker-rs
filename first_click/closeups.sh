#!/usr/bin/env bash
# closeups.sh OUT: pictures to choose and mark from. Films are fetched, looked at and left behind.
#
# drop-*: PisaBench, see drops.py. piq-*: Physics-IQ by Motamed, Culp, Swersky, Jaini and Geirhos,
#         "Do generative video models understand physical principles?" (arXiv 2501.09038), CC BY 4.0.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); out=$1; clips=$(mktemp -d)
mkdir -p "$out"
while IFS=$'\t' read -r name size sum address; do
  curl --silent --show-error --fail --location --retry 3 --max-filesize 100000000 \
    --user-agent video-check/1.0 --output "$clips/$name.mp4" "$address"
  [ "$(stat -c %s "$clips/$name.mp4")" = "$size" ]
  echo "$sum  $clips/$name.mp4" | md5sum --check --quiet
done < "$here/piq.tsv"
/usr/bin/python3 "$here/drops.py" strip "$out" "$clips/piq-0002.mp4:86-97" "$clips/piq-0017.mp4:88-99"
mapfile -t drops < <(cut -d' ' -f1 "$here/closeups.txt" | sort -u | sed -n 's/^drop-//p')
/usr/bin/python3 "$here/drops.py" fetch "$clips" "${drops[@]}"
/usr/bin/python3 "$here/closeups.py" "$here/closeups.txt" "$clips" "$out"
