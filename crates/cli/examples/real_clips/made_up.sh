#!/usr/bin/env bash
# Try everything but the fetching on made-up clips with the names of the real ones, for the
# two commits in commit.txt: made_up.sh <new folder>. The numbers mean nothing.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
tracker=$(git rev-parse --show-toplevel)
mkdir "$1" "$1/clips"
cd "$1"
read -r a b < "$here/commit.txt"
git -C "$tracker" worktree add --quiet --detach "$PWD/A" "$a"
git -C "$tracker" worktree add --quiet --detach "$PWD/B" "$b"
trap 'git -C "$tracker" worktree remove --force "$PWD/A"; git -C "$tracker" worktree remove --force "$PWD/B"' EXIT
unset CARGO_TARGET_DIR
bash "$here/build.sh" A
bash "$here/build.sh" B

# An older ffmpeg has another name for one option.
if ! ffmpeg -hide_banner -h long 2> /dev/null | grep -q -- -fps_mode; then
  mkdir bin
  printf '#!/bin/bash\nexec %q "${@/#-fps_mode/-vsync}"\n' "$(command -v ffmpeg)" > bin/ffmpeg
  chmod +x bin/ffmpeg
  PATH=$PWD/bin:$PATH
fi
# clip <file> <size> <pictures a second> <pictures> <x> <y> [mask]: a dark tile with lines
# on it, with its middle there, in front of a grid. As a mask it is white on black.
clip() {
  local back="gray:s=$2:r=$3,drawgrid=w=97:h=83:c=black" tile="0x202020:s=$8:r=$3,drawgrid=w=31:h=27:c=0xa0a0a0"
  if [ "$7" = mask ]; then back="black:s=$2:r=$3" tile="white:s=$8:r=$3"; fi
  ffmpeg -v error -nostdin -f lavfi -i "color=c=$back" -f lavfi -i "color=c=$tile" \
    -filter_complex "[0][1]overlay=x='$5-w/2':y='$6-h/2'" -frames:v "$4" \
    -c:v libx264 -preset ultrafast -pix_fmt yuv420p -f matroska "clips/$1"
}
clip slide 1920x1080 30 45 '410+0.7*n*n' '350+0.3*n*n' video 300x110
clip slide-masks 1920x1080 30 45 '410+0.7*n*n' '350+0.3*n*n' mask 300x110
clip swing 1920x1080 30 60 '960+500*sin(n/9)' '400+100*cos(n/4.5)' video 200x200
clip swing-masks 1920x1080 30 60 '960+500*sin(n/9)' '400+100*cos(n/4.5)' mask 200x200
clip slr 1920x1080 240 270 '1840-0.2*pow(max(0,n-170),2)' 480 video 40x40
clip phone 1080x1920 60 60 437 '70+0.6*pow(max(0,n-10),2)' video 40x40
clip e.webm 1920x1080 30 1830 '614+200*(1-cos((n-1703)/20))' 780 video 500x500
for n in 01 02 03 04 05 06 07 08 09 10; do
  ln -s slr "clips/a-slr-$n.mov"
  ln -s phone "clips/a-phone-$n.mp4"
done
for n in 01 02 03 04 05; do
  for size in low mid high; do
    ln -s slide "clips/b-slid-$size-$n-video.mp4"
    ln -s slide-masks "clips/b-slid-$size-$n-masks.mp4"
  done
  for size in 45 90 150; do
    ln -s swing "clips/b-pend-$size-$n-video.mp4"
    ln -s swing-masks "clips/b-pend-$size-$n-masks.mp4"
  done
done
bash "$here/follow.sh" "$PWD/clips" "$PWD/results"
