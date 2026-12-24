#!/usr/bin/env bash
# Fetch published clips of a falling ball, check the size and published checksum, and unpack
# them under names of our own. They stay on the runner.
#
# Oziane Lima de Andrade and Jackson Martins de Souza, CC BY 4.0, zenodo.org/records/23146349.
set -euo pipefail
to=$1
mkdir -p "$to"
curl --silent --show-error --fail --location --retry 3 --max-filesize 800000000 \
  --user-agent video-check/1.0 --output "$to/a.zip" \
  "https://zenodo.org/api/records/23146349/files/Radial_Distortion_Dataset.zip/content" 2>/dev/null
[ "$(stat -c %s "$to/a.zip")" = 207316463 ]
echo "1dfc65bc7802d2d10940f3a7b60d55e9  $to/a.zip" | md5sum --check --quiet
python3 -I - "$to" <<'P'
import shutil, sys, zipfile
to = sys.argv[1]
clips = {f"a-phone-{n:02}": f"Experimental_acquisition_Smartphone/Free_fall/{n:02}.mp4" for n in range(1, 11)}
clips |= {f"a-slr-{n:02}": f"Experimental_acquisition_DSLR_Reduced/Free Fall/DSC_{n:04}.MOV" for n in range(1, 11)}
with zipfile.ZipFile(f"{to}/a.zip") as z:
    for name, member in clips.items():
        if z.getinfo(member).file_size > 40_000_000:
            sys.exit(f"{member} is too large")
        with z.open(member) as source, open(f"{to}/{name}.{member[-3:].lower()}", "xb") as out:
            shutil.copyfileobj(source, out)
P
rm "$to/a.zip"
