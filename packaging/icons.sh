#!/bin/bash
# Turn the website's icon into the kinds that Windows and macOS want: icons.sh OUTPUT_FOLDER
# Needs rsvg-convert, icotool and png2icns.
set -euo pipefail

out=$1
work=$(mktemp -d)
mkdir -p "$out"
for size in 16 24 32 48 64 128 256 512 1024; do
  rsvg-convert -w "$size" -h "$size" site/static/icon.svg -o "$work/$size.png"
done
cd "$work"
icotool -c -o icon.ico 16.png 24.png 32.png 48.png 64.png 256.png
png2icns icon.icns 16.png 32.png 48.png 128.png 256.png 512.png 1024.png
cd - >/dev/null
cp "$work"/icon.{ico,icns} "$out/"
