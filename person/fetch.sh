#!/usr/bin/env bash
# Fetch three published clips into an empty folder, check each archive's size and published
# checksum, and unpack only those that are named. Nothing here is kept.
#
# drop, fast: Oziane Lima de Andrade and Jackson Martins de Souza, CC BY 4.0, zenodo.org/records/23146349.
# swing: Delfys75 by Castañeda Garcia, Warchocki, van Gemert, Brinks and Tömen, arxiv.org/abs/2410.01376,
#        shared by Jaswar on Kaggle under the MIT licence.
set -euo pipefail
to=$1
mkdir "$to"
get() { # name, size, checksum, address
  curl --silent --show-error --fail --location --retry 3 --max-filesize 800000000 \
    --user-agent video-check/1.0 --output "$to/$1" "$4" 2>/dev/null ||
    { echo "$1 could not be fetched"; exit 1; }
  [ "$(stat -c %s "$to/$1")" = "$2" ] || { echo "$1 has the wrong size"; exit 1; }
  echo "$3  $to/$1" | md5sum --check --quiet
  echo "$1: $2 bytes, checksum right"
}
get a.zip 207316463 1dfc65bc7802d2d10940f3a7b60d55e9 \
  "https://zenodo.org/api/records/23146349/files/Radial_Distortion_Dataset.zip/content"
get b.zip 739921248 7366b55f2ea50070fe1e228c22f5656b \
  https://www.kaggle.com/api/v1/datasets/download/jaswar/physical-parameter-prediction
python3 -I - "$to" <<'P'
import shutil, sys, zipfile
to = sys.argv[1]
for archive, member, name in (("a.zip", "Experimental_acquisition_Smartphone/Free_fall/10.mp4", "drop.mp4"),
                              ("a.zip", "Experimental_acquisition_DSLR_Reduced/Free Fall/DSC_0010.MOV", "fast.mov"),
                              ("b.zip", "output_selected/pendulum/pendulum_45/01/video.mp4", "swing.mp4")):
    with zipfile.ZipFile(f"{to}/{archive}") as z:
        if z.getinfo(member).file_size > 200_000_000:
            sys.exit("A clip is too large")
        # Reading to the end also checks the member's own checksum.
        with z.open(member) as source, open(f"{to}/{name}", "xb") as out:
            shutil.copyfileobj(source, out)
P
rm "$to/a.zip" "$to/b.zip"
# The same fall a third as large, so that the ball is about 7 px in radius.
ffmpeg -v error -i "$to/fast.mov" -vf scale=640:360:flags=area -c:v libx264 -crf 18 -an \
  -fps_mode passthrough "$to/small.mp4" < /dev/null
