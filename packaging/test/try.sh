#!/bin/bash
# Install or unpack a download as a person would, and open a clip with it:
# try.sh DOWNLOAD CLIP PICTURE_OF_THE_SCREEN
# Unless WINDOW_OPENS_CLIPS is true, the window only starts.
set -euo pipefail

download=$1 clip=$PWD/$2 picture=$3
name="Open Physics Tracker"
here=$(dirname "$0")

if command -v ffmpeg || [ -e /opt/homebrew/bin/ffmpeg ] ||
  [ -e /usr/local/bin/ffmpeg ] || [ -e /usr/bin/ffmpeg ]; then
  echo "This computer has an ffmpeg of its own, so the test would prove nothing" >&2
  exit 1
fi

# With the rights of an ordinary user, although a runner's user is an administrator.
install_on_windows() {
  printf '%s\r\n' '@echo off' 'cd /d "%~dp0"' '%SystemRoot%\System32\whoami.exe /groups > groups.txt' \
    "start /wait \"\" \"$(cygpath -aw "$download")\" /VERYSILENT /SUPPRESSMSGBOXES /LOG=setup.log" \
    '>done.txt echo %errorlevel%' >install.cmd
  powershell -Command "runas /trustlevel:0x20000 '$(cygpath -aw install.cmd)'"
  for _ in $(seq 60); do
    if [ -s done.txt ]; then break; fi
    sleep 2
  done
  grep 'S-1-5-32-544' groups.txt | grep 'deny only'
  tail -5 setup.log
  [ "$(tr -d '\r\n ' <done.txt)" = 0 ]
}

signed_on_windows() {
  local file
  for file; do
    powershell -Command "if ((Get-AuthenticodeSignature '$(cygpath -aw "$file")').Status -ne 'Valid') { exit 1 }"
  done
}

case $download in
  *.tar.gz)
    mkdir unpacked
    tar -C unpacked -xzf "$download"
    folder=$(echo "$PWD"/unpacked/*)
    start=(xvfb-run -a -s "-screen 0 1280x800x24" python3 "$here/seen.py" "$picture" "$folder/$name")
    ;;
  *.zip)
    7z x -bso0 -ounpacked "$download"
    folder=$PWD/unpacked/$name
    start=(python3 "$here/seen.py" "$picture" "$folder/$name.exe")
    ;;
  *.exe)
    install_on_windows
    folder=$(cygpath -u "$LOCALAPPDATA")/Programs/$name
    start=(python3 "$here/seen.py" "$picture" "$folder/$name.exe")
    ;;
  *.dmg)
    hdiutil attach -nobrowse -readonly -mountpoint "$PWD/mounted" "$download"
    cp -R "mounted/$name.app" /Applications/
    hdiutil detach mounted
    codesign --verify --deep --strict --verbose "/Applications/$name.app"
    folder="/Applications/$name.app/Contents/MacOS"
    lipo "$folder/$name" -verify_arch arm64 x86_64
    start=(python3 "$here/seen.py" "$picture" open "/Applications/$name.app" --args)
    ;;
esac

ls -l "$folder"
case $download in
  *unsigned*) ;;
  *.dmg)
    xcrun stapler validate "$download"
    spctl --assess --type execute --verbose "/Applications/$name.app"
    ;;
  *.exe) signed_on_windows "$download" "$folder/$name.exe" "$folder/opt-track.exe" ;;
  *.zip) signed_on_windows "$folder/$name.exe" "$folder/opt-track.exe" ;;
esac
"$folder/ffmpeg" -v error -i "$clip" -f framecrc - >frames.txt
[ "$(grep -vc '^#' frames.txt)" = 60 ]
"$folder/opt-track" info "$clip" | tee said.txt
grep -q '640 x 480 pixels, 60 frames' said.txt
if [ "$WINDOW_OPENS_CLIPS" = true ]; then
  "${start[@]}" "$clip"
else
  "$folder/$name"
  echo "::warning::The window is still an empty program. It started, but was not asked to open a clip."
fi

if [ "${download##*.}" = exe ]; then
  shortcut="$(cygpath -u "$APPDATA")/Microsoft/Windows/Start Menu/Programs/$name.lnk"
  # Windows' list of installed programs, under the AppId in setup.iss.
  entry='HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{1C4A45FC-FDB1-4F01-8C28-579A9A15C031}_is1'
  ls -l "$shortcut"
  reg query "$entry"
  if [ "$WINDOW_OPENS_CLIPS" = true ]; then taskkill //F //IM "$name.exe"; fi
  "$folder/unins000.exe" //VERYSILENT //SUPPRESSMSGBOXES
  # The uninstaller goes on in the background, to remove itself.
  for _ in $(seq 30); do
    if [ ! -e "$folder" ]; then break; fi
    sleep 2
  done
  if [ -e "$folder" ]; then
    ls -R "$folder"
    exit 1
  fi
  if [ -e "$shortcut" ] || reg query "$entry"; then
    echo "The Start menu or the list of installed programs still has it" >&2
    exit 1
  fi
  echo "Uninstalled, with nothing left behind"
fi
