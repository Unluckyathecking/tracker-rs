"""Films of dropped objects, taken one by one from a large published archive.

    drops.py overview OUT      sheets with the first picture of every film, to choose set-ups by eye
    drops.py strips OUT ID...  twelve moments of each of these films, or of frames A to B in ID:A-B
    drops.py strip OUT FILM... the same, FILM or FILM:A-B, of films that are here already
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

from PIL import Image, ImageDraw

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
    each = ACROSS * DOWN
    for first in range(0, len(names), each):
        sheet = Image.new("RGB", (ACROSS * SIDE, DOWN * SIDE))
        draw = ImageDraw.Draw(sheet)
        for k, name in enumerate(names[first : first + each]):
            picture = Image.open(io.BytesIO(archive.read(pictures[name]))).convert("RGB")
            picture.thumbnail((SIDE, SIDE))
            at = (k % ACROSS * SIDE, k // ACROSS * SIDE)
            sheet.paste(picture, at)
            draw.rectangle((*at, at[0] + 34, at[1] + 14), fill="white")
            draw.text((at[0] + 4, at[1] + 2), name, fill="red")
        sheet.save(out / f"sheet-{first:04}.png")
    (out / "names.txt").write_text("".join(f"{n} {films[n].file_size}\n" for n in names))


def strips(archive, out, wanted):
    films = members(archive, "movie.mp4")
    for part in wanted:
        name, _, between = part.partition(":")
        folder = films[name].filename.rsplit("/", 1)[0] + "/"
        others = [i.filename[len(folder) :] for i in archive.infolist() if i.filename.startswith(folder)]
        film = out / f"{name}.mp4"
        film.write_bytes(archive.read(films[name]))
        strip(film, between, out, [o for o in others if not o.endswith(".jpg")])
        film.unlink()


def strip(film, between, out, others=""):
    """Twelve moments of one film, the whole of it or frames A to B."""
    asked = "stream=width,height,avg_frame_rate,nb_read_packets"
    facts = run("ffprobe", "-v", "error", "-select_streams", "v:0", "-count_packets", "-show_entries", asked,
                "-of", "csv=p=0", film).decode().strip()
    first, last = map(int, between.split("-")) if between else (0, int(facts.split(",")[-1]) - 1)
    chosen = sorted({round(first + k * (last - first) / 11) for k in range(12)})
    pick = "+".join(f"eq(n\\,{f})" for f in chosen)
    run("ffmpeg", "-v", "error", "-nostdin", "-i", film, "-vf",
        f"select={pick},scale=480:-2,tile=6x2", "-frames:v", "1", out / f"{film.stem}.png")
    with (out / "facts.txt").open("a") as notes:
        print(film.stem, facts, chosen, others, file=notes)


def run(*command):
    return subprocess.run([str(part) for part in command], check=True, capture_output=True, timeout=300).stdout


def main(what, out, *wanted):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    if what == "strip":
        return [strip(Path(film), between, out) for film, _, between in (part.partition(":") for part in wanted)]
    with zipfile.ZipFile(io.BufferedReader(Remote(), 1 << 16)) as archive:
        if what == "overview":
            return overview(archive, out)
        if what == "strips":
            return strips(archive, out, wanted)
        films = members(archive, "movie.mp4")
        for name in wanted:
            (out / f"drop-{name}.mp4").write_bytes(archive.read(films[name]))
    return None


if __name__ == "__main__":
    main(*sys.argv[1:])
