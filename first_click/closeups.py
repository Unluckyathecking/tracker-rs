"""Enlarged pictures with numbered ticks, to mark an object by hand. Nothing here runs the tracker.

    closeups.py LIST CLIPS OUT

LIST has a line for each picture: film, frame, middle x, middle y, and how much of the film to show.
"""
import csv
import io
import subprocess
import sys
from itertools import groupby
from pathlib import Path

from PIL import Image, ImageDraw

SIDE = 840


def close(film, frame, x, y, across):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-nostdin", "-i", str(film), "-vf", f"select=eq(n\\,{frame})", "-frames:v", "1",
         "-f", "image2pipe", "-c:v", "ppm", "-"], check=True, capture_output=True, timeout=300).stdout
    size, picture = picture_of(raw)
    left, top, zoom = x - across / 2, y - across / 2, SIDE / across
    part = picture.transform((SIDE, SIDE), Image.Transform.AFFINE, (1 / zoom, 0, left, 0, 1 / zoom, top), Image.Resampling.BICUBIC)
    draw = ImageDraw.Draw(part)
    step = next(s for s in (5, 10, 20, 50, 100) if across / s <= 14)
    for v in range(int(left // step + 1) * step, int(left + across) + 1, step):
        at = (v - left) * zoom
        draw.line((at, 0, at, SIDE), fill=(255, 0, 0) if v % (step * 2) == 0 else (0, 90, 255), width=1)
        draw.text((at + 2, SIDE - 12), str(v), fill="red", stroke_width=2, stroke_fill="white")
    for v in range(int(top // step + 1) * step, int(top + across) + 1, step):
        at = (v - top) * zoom
        draw.line((0, at, SIDE, at), fill=(255, 0, 0) if v % (step * 2) == 0 else (0, 90, 255), width=1)
        draw.text((2, at + 1), str(v), fill="red", stroke_width=2, stroke_fill="white")
    draw.text((60, 2), f"{film.stem} f{frame} {size}", fill="red", stroke_width=2, stroke_fill="white")
    return part


def picture_of(raw):
    picture = Image.open(io.BytesIO(raw)).convert("RGB")
    return picture.size, picture


def main(listed, clips, out):
    with open(listed) as text:
        rows = [row for row in csv.reader(text, delimiter=" ") if row]
    for name, those in groupby(rows, key=lambda row: row[0]):
        parts = [close(clips / f"{name}.mp4", int(f), *map(float, where)) for _, f, *where in those]
        sheet = Image.new("RGB", (SIDE * len(parts), SIDE))
        for k, part in enumerate(parts):
            sheet.paste(part, (k * SIDE, 0))
        sheet.save(out / f"{name}.png")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
