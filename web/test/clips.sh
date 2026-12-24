#!/usr/bin/env bash
# Clips of every kind a student may have, from two lossless ones, in this folder.
set -euo pipefail
# Times are kept as they are instead of being rounded to an even frame rate.
make() {
  ffmpeg -nostdin -loglevel error -i "$1" -fps_mode passthrough -enc_time_base 1:60000 "${@:3}" "$2"
}
h264=(-c:v libx264 -preset veryfast -g 48 -pix_fmt yuv420p)
hevc=(-c:v libx265 -preset veryfast -tag:v hvc1)
quiet=log-level=error:keyint=48

make even.nut h264.mp4 "${h264[@]}"
make even.nut h264.mkv "${h264[@]}"
make uneven.nut h264-uneven.mov "${h264[@]}"
make even.nut h264-full-range.mp4 "${h264[@]}" -vf scale=out_range=full -color_range pc
# Stored narrow and shown full width, as some camcorders do.
make even.nut h264-wide-pixels.mp4 "${h264[@]}" -vf scale=1440:1080,setsar=4/3
make even.nut h264-cropped.mp4 "${h264[@]}" -vf scale=638:362
make even.nut h264-10-bit.mp4 "${h264[@]}" -pix_fmt yuv420p10le
make uneven.nut hevc.mp4 "${hevc[@]}" -pix_fmt yuv420p -x265-params "$quiet"
make uneven.nut hevc-10-bit.mov "${hevc[@]}" -pix_fmt yuv420p10le -x265-params "$quiet"
# High dynamic range, as newer phones record.
hdr=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc:range=tv
make uneven.nut hevc-hdr.mov "${hevc[@]}" -vf "format=yuv420p10le,setparams=$hdr" \
  -x265-params "$quiet:colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc:range=limited"
ffprobe -v error -show_streams hevc-hdr.mov | grep -x color_transfer=arib-std-b67
make even.nut vp8.webm -c:v libvpx -deadline realtime -cpu-used 8 -b:v 8M
make even.nut vp9.webm -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -row-mt 1 -b:v 8M
make even.nut vp9-tagged.webm -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -row-mt 1 -b:v 8M \
  -vf setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv
make even.nut av1.mp4 -c:v libsvtav1 -preset 12
make even.nut mpeg4.mp4 -c:v mpeg4 -q:v 3

# The same pictures, cut, delayed, in pieces and turned, as phones and editors do.
copy() { ffmpeg -nostdin -loglevel error "${@:3}" -i "$1" -c copy "$2"; }
copy h264.mp4 h264-cut.mp4 -ss 0.52
copy h264.mp4 h264-late.mp4 -itsoffset 0.25
copy h264.mp4 h264-turned.mp4 -display_rotation 90
copy h264.mp4 h264-mirrored.mp4 -display_rotation 180 -display_hflip
copy hevc-10-bit.mov hevc-10-bit-turned.mov -display_rotation 270
ffmpeg -nostdin -loglevel error -i h264.mp4 -c copy -movflags +frag_keyframe+empty_moov h264-pieces.mp4
# Pictures stored first but numbered second, with sound, each with its own edit list.
ffmpeg -nostdin -loglevel error -ss 0.52 -i h264.mp4 -f lavfi -i sine=duration=3 \
  -map 0:v -map 1:a -c:v copy -c:a aac \
  -use_stream_ids_as_track_ids 1 -streamid 0:2 -streamid 1:1 h264-sound.mp4
# Pictures stored after a whole one may be shown before it, and need some from before it.
# Then the same with the first part cut off, which leaves those that nobody can decode.
open=keyint=48:min-keyint=48:scenecut=0:open-gop=1
make even.nut hevc-open.mp4 "${hevc[@]}" -pix_fmt yuv420p -x265-params "log-level=error:$open"
make even.nut h264-open.mp4 "${h264[@]}" -x264-params "$open"
for kind in hevc h264; do
  ffmpeg -nostdin -loglevel error -i "$kind-open.mp4" -c copy \
    -f segment -segment_times 0.7 "$kind-part-%d.mkv"
  mv "$kind-part-1.mkv" "$kind-after-cut.mkv"
  rm "$kind-part-0.mkv"
done
# HEVC may also have pictures shown before a whole one that need nothing before it.
make even.nut hevc-sound.mp4 "${hevc[@]}" -pix_fmt yuv420p \
  -x265-params log-level=error:keyint=48:min-keyint=48:scenecut=0:b-adapt=0:bframes=2:open-gop=0:radl=2
ffmpeg -nostdin -loglevel error -i hevc-sound.mp4 -c copy \
  -f segment -segment_times 0.7 hevc-sound-%d.mkv
mv hevc-sound-1.mkv hevc-early.mkv
rm hevc-sound-0.mkv hevc-sound.mp4
# The end hidden by the edit list, after 1.234 seconds.
python3 - h264.mp4 h264-trimmed.mp4 <<'END'
import sys
file = bytearray(open(sys.argv[1], "rb").read())
length = file.index(b"elst") + 12
file[length : length + 4] = (1234).to_bytes(4, "big")
open(sys.argv[2], "wb").write(file)
END
# Good encoders of VP8 add pictures that are never shown and only help to decode others.
# With this clock, as is usual, each has the time of the one shown after it.
hiding=(-c:v libvpx -deadline good -cpu-used 4 -b:v 4M -g 48 -auto-alt-ref 1 -lag-in-frames 25
  -enc_time_base 1:60)
make even.nut vp8-pass.webm "${hiding[@]}" -pass 1
make even.nut vp8-hidden.webm "${hiding[@]}" -pass 2
rm vp8-pass.webm ffmpeg2pass-0.log
# A whole picture in the middle, stored with the one before it. That takes pictures
# this small, as ffmpeg otherwise starts a new part of the file at each whole one.
make even.nut vp8-jump.webm -c:v libvpx -deadline realtime -cpu-used 8 -b:v 500k -g 1000 \
  -vf scale=1280:720 -force_key_frames 'expr:eq(n,63)' -cluster_time_limit 1020
# Then one hidden that has a time of its own, and some with one picture wiped to zeros.
python3 "$(dirname "$0")/vp8.py"
rm even.nut uneven.nut
