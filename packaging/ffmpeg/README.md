# The ffmpeg we ship

FFmpeg 9.0.3, unmodified, from [ffmpeg.org](https://ffmpeg.org/download.html), with only the parts this program uses. It is about 9 MB on Linux, 12 MB on Windows and 18 MB on macOS, where one file serves both Apple and Intel processors.

## Building it

```
packaging/ffmpeg/build.sh linux|windows|macos OUTPUT_FOLDER
```

It needs a C compiler, make, gpg and nasm. The Windows one is built on Linux and also needs `gcc-mingw-w64-x86-64`. The script checks the download against a pinned SHA-256 and FFmpeg's signing key, and stops if the result is not "LGPL version 2.1 or later" or needs a library that a computer may lack. To move to another version, change the three lines at its top.

The [ffmpeg workflow](../../.github/workflows/ffmpeg.yml) builds every target, then on fresh machines runs our tests with it and compares what it decodes with a full ffmpeg ([clips.sh](clips.sh)). Each result is kept as a workflow artifact. The workflow also runs when the code that uses ffmpeg changes, and builds again only when `build.sh` has changed.

It is built for 64-bit Windows, macOS 11 or later, and x86-64 Linux with glibc 2.35 or later. The workflow tests it on Windows Server 2025, macOS 26 (Apple), macOS 15 (Intel) and Ubuntu 26.04 only. The macOS file has only an ad hoc signature, so the installer has to sign it.

## What it cannot read

- AV1. FFmpeg's own decoder [works only through a graphics chip](https://github.com/FFmpeg/FFmpeg/blob/n9.0.3/libavcodec/av1dec.c), and decoding without one needs another library, such as dav1d.
- QuickTime files with compressed headers and Matroska files with zlib-compressed tracks, because zlib is left out.
- TIFF pictures compressed with Deflate, because zlib is left out. LZW and none are read.
- Less common codecs, such as Cinepak, Sorenson Video 1 and 3, Indeo, DNxHD, CineForm, HuffYUV and screen recordings in FLV or WMV.

## Shipping it

FFmpeg is under the [LGPL 2.1 or later](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html). Sections 1 and 4 cover passing on an unmodified program. They ask for:

- its copyright notices and a copy of the licence, `COPYING.LGPLv2.1`, with the program;
- the complete source, including the scripts used to build it. For downloads, section 4 accepts "offering equivalent access to copy the source code from the same place".

Each workflow artifact holds the program, `COPYING.LGPLv2.1`, the source archive it was built from, `build.sh`, and the configure line in `configure.txt`. The plan is to publish the last three beside every download that contains the program.

FFmpeg's [checklist](https://ffmpeg.org/legal.html) also suggests a line on the download page and in the About box, for example:

> This software uses code of [FFmpeg](https://ffmpeg.org) licensed under the [LGPLv2.1](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html) and its source can be downloaded here (link).

Two notices come from code inside it:

- FFmpeg's `LICENSE.md` asks anyone who ships only the program to credit the Independent JPEG Group. The files' own wording is: "this software is based in part on the work of the Independent JPEG Group".
- The Windows program contains parts of the mingw-w64 runtime, which asks for its notice to be included. That is `COPYING.mingw-w64` in the artifact. It also contains parts of GCC's runtime, covered by the [GCC Runtime Library Exception](https://www.gnu.org/licenses/gcc-exception-3.1.html).

## Not settled

- Patents. The LGPL covers copyright. H.264, HEVC and some other formats have patent licensing programmes, such as [Via LA](https://www.via-la.com/licensing-programs/) and [Access Advance](https://accessadvance.com/). FFmpeg's [legal page](https://ffmpeg.org/legal.html) says its developers do not know which patents apply. Whether shipping these decoders needs a licence has not been looked into.
- Nobody qualified has reviewed this page.
