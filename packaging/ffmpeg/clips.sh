#!/usr/bin/env bash
# Check that our ffmpeg decodes common codecs exactly as a full one does.
# clips.sh make FOLDER   write clips and what a full ffmpeg on PATH sees in them
# clips.sh check FOLDER  compare that with what $TRACKER_FFMPEG sees
set -euo pipefail

# The time and checksum of every picture. The options make every processor agree.
pictures() {
  "$@" -map 0:v:0 -idct simple -flags +bitexact -fps_mode passthrough -f framecrc - |
    tr -d '\r' | grep -v '^#' | cut -d, -f3,6
}

make_clip() {
  ffmpeg -loglevel error -nostdin -y -f lavfi -i testsrc2=size=352x288:rate=25:duration=2 \
    -f lavfi -i sine=duration=2 "${@:2}" "$1"
  pictures ffmpeg -loglevel error -nostdin -idct simple -flags +bitexact -i "$1" >"$1.txt"
  test "$(wc -l <"$1.txt")" -ge 49
}

make_clips() {
  make_clip h264.mp4 -c:v libx264 -pix_fmt yuv420p
  make_clip h264.mts -c:v libx264 -pix_fmt yuv420p -c:a ac3 -f mpegts
  make_clip h264.flv -c:v libx264 -pix_fmt yuv420p -c:a aac
  make_clip hevc.mov -c:v libx265 -pix_fmt yuv420p -tag:v hvc1
  make_clip hevc-10-bit.mov -c:v libx265 -pix_fmt yuv420p10le -tag:v hvc1
  make_clip vp8.webm -c:v libvpx
  make_clip vp9.webm -c:v libvpx-vp9
  make_clip mpeg1.mpg -c:v mpeg1video
  make_clip mpeg2.mpg -c:v mpeg2video -f vob
  make_clip mpeg4.avi -c:v mpeg4 -bf 2
  make_clip msmpeg4v3.avi -c:v msmpeg4
  make_clip mjpeg.avi -c:v mjpeg -pix_fmt yuvj422p
  make_clip prores.mov -c:v prores_ks
  make_clip dv.mov -c:v dvvideo -s 720x576 -pix_fmt yuv420p
  make_clip dv.avi -c:v dvvideo -s 720x576 -pix_fmt yuv420p
  make_clip h263.3gp -c:v h263 -an
  make_clip wmv1.wmv -c:v wmv1
  make_clip wmv2.wmv -c:v wmv2
  make_clip flv1.flv -c:v flv
  make_clip theora.ogv -c:v libtheora
  make_clip animation.gif -an
}

check_clips() {
  local failed=0 formats expected
  formats=$(sed -n 's/^const FORMATS: &str = "\(.*\)";/\1/p' "$program_rs")
  for expected in *.txt; do
    if pictures "$TRACKER_FFMPEG" -loglevel error -nostdin -protocol_whitelist file \
      -format_whitelist "$formats" -idct simple -flags +bitexact \
      -i "${expected%.txt}" | cmp - "$expected"; then
      echo "same: ${expected%.txt}"
    else
      echo "DIFFERENT: ${expected%.txt}"
      failed=1
    fi
  done
  return $failed
}

program_rs=$(cd "$(dirname "$0")" && pwd)/../../crates/core/src/video/program.rs
mkdir -p "$2"
cd "$2"
case $1 in
  make) make_clips ;;
  check) check_clips ;;
esac
