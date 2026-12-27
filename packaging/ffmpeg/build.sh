#!/usr/bin/env bash
# Build the small LGPL ffmpeg that ships with the program.
# Usage: build.sh linux|windows|macos OUTPUT_FOLDER
# Needs a C compiler, make, gpg and nasm. Windows is built on Linux with mingw-w64.
set -euo pipefail

version=9.0.3
sha256=ca9648b3add91f598ae8fecdddc18d8e58adc210efff22fd14a3ed39664aa7da
signer=FCF986EA15E6E293A5644F10B4322F04D67658D8 # from ffmpeg.org/download.html

target=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
work=$(mktemp -d)
cp "$0" "$out" # The licence counts build scripts as part of the source.

# Reading: the containers in FORMATS (crates/core/src/video/program.rs) and the
# codecs usually found in them. dv is used inside avi and mov. The raw stream
# formats on the second line are how ffmpeg recognises the video in .mpg files.
demuxers=mov,matroska,avi,mpegts,mpegps,asf,flv,ogg,gif,dv,rawvideo
demuxers+=,mpegvideo,m4v,h264,hevc
decoders=h264,hevc,vp8,vp9,mpeg1video,mpeg2video,mpeg4,mjpeg,prores,dvvideo
decoders+=,h263,msmpeg4v1,msmpeg4v2,msmpeg4v3,wmv1,wmv2,wmv3,vc1
decoders+=,flv,vp6,vp6a,vp6f,theora,vp3,gif,ffv1,rawvideo
# Numbered pictures, with mjpeg above. The program decodes PNG by itself.
decoders+=,bmp,tiff
# The audio parsers save ffmpeg from reading far ahead to learn about sound it
# then ignores.
parsers=h264,hevc,vp3,vp8,vp9,mpegvideo,mpeg4video,h263,mjpeg,vc1,gif
parsers+=,aac,ac3,mpegaudio
# ffmpeg adds the filters for rotation by itself.
filters=scale,format,null,setpts,settb,setsar,showinfo

# Writing: raw pictures, frame listings and the program's own clips.
encoders=rawvideo,wrapped_avframe,mpeg4,ffv1
muxers=rawvideo,framecrc,null,mp4,matroska

# Only the tests use these and lavfi below. Together they add under 0.2 MB.
encoders+=,mpeg2video,mjpeg
muxers+=,avi,mpegts
decoders+=,wrapped_avframe
filters+=,color,drawbox

options=(
  --disable-everything --disable-autodetect --disable-network --disable-doc
  --disable-ffplay --disable-ffprobe --disable-swresample --disable-checkasm
  --disable-debug --fatal-warnings
  "--enable-protocol=file,pipe" --enable-bsf=extract_extradata --enable-indev=lavfi
  "--enable-demuxer=$demuxers" "--enable-decoder=$decoders"
  "--enable-parser=$parsers" "--enable-filter=$filters"
  "--enable-encoder=$encoders" "--enable-muxer=$muxers"
)

fetch() {
  local tar=ffmpeg-$version.tar.xz
  cd "$work"
  curl -sSf --retry 3 -O "https://ffmpeg.org/releases/$tar" \
    -O "https://ffmpeg.org/releases/$tar.asc" -O https://ffmpeg.org/ffmpeg-devel.asc
  echo "$sha256  $tar" | shasum -a 256 -c -
  mkdir -m 700 keys
  gpg --homedir keys --quiet --import ffmpeg-devel.asc
  gpg --homedir keys --status-fd 1 --verify "$tar.asc" "$tar" | grep "VALIDSIG $signer"
  tar -xJf "$tar"
  # Whoever gets the program must be able to get exactly this source.
  cp "$tar" "ffmpeg-$version/COPYING.LGPLv2.1" "$out"
  : >"$out/configure.txt"
}

# build FOLDER [CONFIGURE_OPTION...]
build() {
  mkdir "$work/$1"
  cd "$work/$1"
  shift
  set -- "${options[@]}" "$@"
  { printf './configure' && printf ' %q' "$@" && echo; } >>"$out/configure.txt"
  "$work/ffmpeg-$version/configure" "$@" >configure.out || {
    tail -n 30 configure.out ffbuild/config.log
    exit 1
  }
  cat configure.out
  grep -qx 'License: LGPL version 2.1 or later' configure.out
  make -j"$(getconf _NPROCESSORS_ONLN)" >make.out
}

# Fail if the program needs a library, read from stdin, that the system may lack.
only_needs() {
  local libraries
  libraries=$(sort -fu)
  printf 'Needs:\n%s\n' "$libraries"
  ! grep -vixE "$1" <<<"$libraries"
}

fetch
case $target in
  linux)
    build linux
    cp ffmpeg "$out"
    cd "$out"
    readelf -d ffmpeg | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' |
      only_needs 'lib(c|m)\.so\.6|ld-linux-x86-64\.so\.2'
    echo "Newest glibc symbol: $(objdump -T ffmpeg | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n 1)"
    ;;
  windows)
    build windows --target-os=mingw32 --arch=x86_64 --enable-cross-compile \
      --cross-prefix=x86_64-w64-mingw32- --pkg-config=pkg-config \
      --disable-pthreads --enable-w32threads --extra-ldflags=-static
    cp ffmpeg.exe "$out"
    # Parts of the mingw-w64 runtime are linked in, and ask for their notice.
    cp /usr/share/doc/mingw-w64-x86-64-dev/copyright "$out/COPYING.mingw-w64"
    cd "$out"
    x86_64-w64-mingw32-objdump -p ffmpeg.exe | sed -n 's/.*DLL Name: //p' |
      only_needs '(kernel32|msvcrt|user32|advapi32|shell32|ole32|psapi|bcrypt)\.dll'
    ;;
  macos)
    for arch in arm64 x86_64; do
      build $arch --target-os=darwin --arch=$arch --enable-cross-compile \
        "--cc=clang -arch $arch" --extra-cflags=-mmacosx-version-min=11.0 \
        --extra-ldflags=-mmacosx-version-min=11.0
    done
    cd "$out"
    lipo -create "$work/arm64/ffmpeg" "$work/x86_64/ffmpeg" -output ffmpeg
    codesign --force --sign - ffmpeg
    lipo -info ffmpeg
    otool -l ffmpeg | grep minos
    otool -L ffmpeg | sed -n 's/^[[:space:]]*\(.*\) (compat.*/\1/p' |
      only_needs '/usr/lib/libSystem\.B\.dylib|/System/Library/Frameworks/.*'
    ;;
esac
ls -l "$out"
