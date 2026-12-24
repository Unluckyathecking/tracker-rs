"""Films of dropped objects, taken one by one from a large published archive.

    drops.py overview OUT      sheets with the first picture of every film, to choose set-ups by eye
    drops.py fetch OUT ID...   the chosen films

The films are PisaBench by C. Li and others, "PISA Experiments: Exploring Physics Post-Training for
Video Diffusion Models by Watching Stuff Drop" (arXiv 2503.09595), Apache-2.0. The archive is
11.5 GB, so only the parts asked for are fetched, from one fixed revision. The archive's own check
on each part is tested when it is read. Nothing of it is kept here.
"""

import io
import re
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path

ADDRESS = (
    "https://huggingface.co/datasets/nyu-visionx/pisa-experiments/resolve/"
    "8f66e855fca40b7d9ab7ef947c51b52668adc762/pisabench/real.zip"
)
SIZE = 11_463_247_189
BLOCK = 4_000_000
ACROSS, DOWN, SIDE = 8, 6, 240


class Remote(io.RawIOBase):
    """A file on a server, read in blocks."""

    def __init__(self):
        self.at, self.start, self.block = 0, 0, b""

    def seekable(self):
        return True

    def readable(self):
        return True

    def tell(self):
        return self.at

    def seek(self, offset, whence=0):
        self.at = offset + (0, self.at, SIZE)[whence]
        return self.at

    def readinto(self, into):
        if self.at >= SIZE:
            return 0
        if not self.start <= self.at < self.start + len(self.block):
            self.start, self.block = self.at, ask(self.at, min(self.at + BLOCK, SIZE) - 1)
        part = self.block[self.at - self.start :][: len(into)]
        into[: len(part)] = part
        self.at += len(part)
        return len(part)


def ask(first, last):
    request = urllib.request.Request(
        ADDRESS, headers={"Range": f"bytes={first}-{last}", "User-Agent": "video-check/1.0"}
    )
    with urllib.request.urlopen(request, timeout=120) as reply:
        if reply.status != 206 or not reply.headers["Content-Range"].endswith(f"/{SIZE}"):
            sys.exit("the archive is not the one listed")
        return reply.read()


def members(archive, ending):
    """The archive's files of one name, by the number of their film."""
    found = {}
    for info in archive.infolist():
        match = re.fullmatch(rf"(?:[^/]+/)*(\d{{4}})/{re.escape(ending)}", info.filename)
        if match and "__MACOSX" not in info.filename:
            found[match[1]] = info
    return found


def overview(archive, out):
    pictures = members(archive, "00000.jpg")
    films = members(archive, "movie.mp4")
    print(f"{len(films)} films, {len(pictures)} first pictures")
    names = sorted(pictures)
    for k, name in enumerate(names):
        (out / f"{k:04}.jpg").write_bytes(archive.read(pictures[name]))
    each = ACROSS * DOWN
    for sheet in range(0, len(names), each):
        number = r"%{eif\:n+" + str(sheet) + r"\:d}"
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-start_number", str(sheet), "-i", out / "%04d.jpg",
             "-frames:v", "1", "-vf",
             f"scale={SIDE}:{SIDE}:force_original_aspect_ratio=decrease,pad={SIDE}:{SIDE}:-1:-1,"
             f"drawtext=text='{number}':x=4:y=4:fontsize=22:fontcolor=red:box=1:boxcolor=white,"
             f"tile={ACROSS}x{DOWN}", out / f"sheet-{sheet:04}.png"],
            check=True, stdin=subprocess.DEVNULL,
        )  # fmt: skip
    for k in range(len(names)):
        (out / f"{k:04}.jpg").unlink()
    (out / "names.txt").write_text("".join(f"{k} {n} {films[n].file_size}\n" for k, n in enumerate(names)))


def main(what, out, *wanted):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BufferedReader(Remote(), 1 << 16)) as archive:
        if what == "overview":
            return overview(archive, out)
        films = members(archive, "movie.mp4")
        for name in wanted:
            (out / f"drop-{name}.mp4").write_bytes(archive.read(films[name]))
    return None


if __name__ == "__main__":
    main(*sys.argv[1:])
