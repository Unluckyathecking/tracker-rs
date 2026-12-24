#!/usr/bin/env bash
# Fetch published clips into an empty folder, check each file's size and published checksum,
# and unpack only the clips that films.py names. Nothing of them is kept.
#
# a-*: Oziane Lima de Andrade and Jackson Martins de Souza, CC BY 4.0, zenodo.org/records/23146349.
# b-*: Delfys75 by Castañeda Garcia, Warchocki, van Gemert, Brinks and Tömen, arxiv.org/abs/2410.01376,
#      shared by Jaswar on Kaggle under the MIT licence.
# e:   Rhetos, "Fadenpendelgeschwindigkeit (2 grad)", CC BY-SA 4.0, Wikimedia Commons.
set -euo pipefail
to=$1
mkdir "$to"
get() { # name, size, checksum program, checksum, address
  curl --silent --show-error --fail --location --retry 3 --max-filesize 800000000 \
    --user-agent video-check/1.0 --output "$to/$1" "$5" 2>/dev/null ||
    { echo "$1 could not be fetched"; exit 1; }
  [ "$(stat -c %s "$to/$1")" = "$2" ] || { echo "$1 has the wrong size"; exit 1; }
  echo "$4  $to/$1" | "$3" --check --quiet
  echo "$1: $2 bytes, checksum right"
}
get a.zip 207316463 md5sum 1dfc65bc7802d2d10940f3a7b60d55e9 \
  "https://zenodo.org/api/records/23146349/files/Radial_Distortion_Dataset.zip/content"
get b.zip 739921248 md5sum 7366b55f2ea50070fe1e228c22f5656b \
  https://www.kaggle.com/api/v1/datasets/download/jaswar/physical-parameter-prediction
get e.webm 31620724 sha1sum 704f6c52f84cc5b45ac13aa7fc36ef9015099729 \
  "https://upload.wikimedia.org/wikipedia/commons/f/f7/Fadenpendelgeschwindigkeit_%282_grad%29.webm"
python3 -I "$(dirname "$0")/films.py" unpack "$to"
rm "$to/a.zip" "$to/b.zip"
