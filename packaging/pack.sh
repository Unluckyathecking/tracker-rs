#!/bin/bash
# Make what people download: pack.sh linux|windows|macos PARTS OUTPUT_FOLDER
# PARTS holds the folders programs-<system>, ffmpeg-<system>, notices and icons.
set -euo pipefail

system=$1 parts=$2 out=$3
name="Open Physics Tracker"
here=$(dirname "$0")
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
work=$(mktemp -d)
ffmpeg=ffmpeg
if [ "$system" = windows ]; then ffmpeg=ffmpeg.exe; fi
mkdir -p "$out"

# The programs, with our ffmpeg beside them, where they look for it first.
programs() {
  mkdir -p "$1"
  cp "$parts/programs-$system"/* "$parts/ffmpeg-$system/$ffmpeg" "$1/"
  chmod +x "$1"/*
}

# Every licence, and ffmpeg's source and configure line.
notices() {
  mkdir -p "$1"
  cp LICENSE "$1/Open Physics Tracker.txt"
  # Its package has the font without this.
  cp crates/core/src/export/graph/DejaVu-LICENSE.txt "$1/DejaVu fonts.txt"
  cp -R "$parts/notices/." "$1/"
  cp -R "$parts/ffmpeg-$system" "$1/ffmpeg"
  rm "$1/ffmpeg/$ffmpeg"
}

pack_linux() {
  local folder="Open-Physics-Tracker-$version"
  programs "$work/$folder"
  notices "$work/$folder/licences"
  tar -C "$work" --owner=0 --group=0 -czf "$out/$folder-linux-x86_64-unsigned.tar.gz" "$folder"
}

pack_windows() {
  local file="Open-Physics-Tracker-$version-windows-x86_64" mark=-unsigned
  if [ "${SIGNED:-false}" = true ]; then mark=; fi
  programs "$work/$name"
  notices "$work/$name/licences"
  (cd "$work" && 7z a -bso0 portable.zip "$name")
  mv "$work/portable.zip" "$out/$file-portable$mark.zip"

  cp "$parts/icons/icon.ico" "$work/$name/"
  VERSION=$version FOLDER=$(cygpath -w "$work/$name") OUT=$(cygpath -aw "$out") \
    FILE="$file-setup$mark" \
    "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" "$here/windows/setup.iss"
}

pack_macos() {
  local app="$work/disk/$name.app" mark=-unsigned
  if [ -n "${MACOS_CERTIFICATE:-}" ]; then mark=; fi
  programs "$app/Contents/MacOS"
  mkdir -p "$app/Contents/Resources"
  notices "$app/Contents/Resources/licences"
  cp "$parts/icons/icon.icns" "$app/Contents/Resources/"
  sed "s/VERSION/$version/" "$here/macos/Info.plist" >"$app/Contents/Info.plist"
  ln -s /Applications "$work/disk/Applications"
  "$here/macos/sign.sh" "$app" "$work/disk" "$out/Open-Physics-Tracker-$version-macos$mark.dmg"
}

"pack_$system"
