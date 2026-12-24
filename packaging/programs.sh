#!/bin/bash
# Build the window and the command: programs.sh OUTPUT_FOLDER TRIPLE...
# Several triples are joined into one program, for macOS.
set -euo pipefail

out=$1
shift
# The oldest macOS that our ffmpeg runs on too.
export MACOSX_DEPLOYMENT_TARGET=11.0
# Otherwise Windows needs a Microsoft package that not every computer has.
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS='-C target-feature=+crt-static'

for triple; do
  rustup target add "$triple"
  cargo build --release --locked -p tracker-app -p tracker-cli --target "$triple"
done

mkdir -p "$out"
gather() {
  local built=() triple
  for triple in "${triples[@]}"; do built+=("target/$triple/release/$1"); done
  if [ "${#built[@]}" -gt 1 ]; then
    lipo -create "${built[@]}" -output "$out/$2"
  else
    cp "${built[0]}" "$out/$2"
  fi
}
triples=("$@")
exe=
case $1 in *windows*) exe=.exe ;; esac
gather "tracker-app$exe" "Open Physics Tracker$exe"
gather "opt-track$exe" "opt-track$exe"

if grep -qa 'VCRUNTIME140' "$out"/*; then
  echo "A program needs the Visual C++ runtime" >&2
  exit 1
fi
