"""Reads a virtual screen, and clicks and types on it. No picture of it is ever saved."""
import io
import subprocess
import time

import numpy as np
from PIL import Image, ImageGrab
from scipy import ndimage

from clips import BITS, CELL, LEFT, TOP


def grab():
    return np.asarray(ImageGrab.grab(xdisplay="").convert("RGB")).astype(int)


def square(mask):
    """The corner and side of the largest patch, if it is about as wide as high."""
    patches, count = ndimage.label(mask)
    if not count:
        return None
    largest = np.argmax(np.bincount(patches.ravel())[1:])
    down, across = ndimage.find_objects(patches)[largest]
    high, wide = down.stop - down.start, across.stop - across.start
    return (across.start, down.start, wide) if wide >= 6 and abs(wide - high) <= 0.2 * wide + 1 else None


def code(screen):
    """The number of the frame on show, and the picture's corner and scale on the screen."""
    r, g, b = np.moveaxis(screen, -1, 0)
    first = square((r > 170) & (g < 90) & (b > 170))
    last = square((r < 90) & (g > 170) & (b < 90))
    if not first or not last or abs(first[1] - last[1]) > 3 or last[0] <= first[0]:
        return None
    scale = (last[0] - first[0]) / ((BITS + 1) * CELL)
    y = round(first[1] + scale * CELL / 2)
    middles = [round(first[0] + scale * CELL * (k + 1.5)) for k in range(BITS)]
    bits = [int(screen[y, x].mean() > 128) for x in middles]
    if sum(bits[:-1]) % 2 != bits[-1]:
        return None
    return sum(bit << k for k, bit in enumerate(bits[:-1])), (first[0] - scale * LEFT, first[1] - scale * TOP, scale)


def words():
    """The words on the screen in lines: each word with its middle."""
    picture = Image.fromarray(grab().astype(np.uint8)).convert("L")
    file = io.BytesIO()
    picture.resize((2 * picture.width, 2 * picture.height), Image.Resampling.LANCZOS).save(file, "PNG")
    table = subprocess.run(["tesseract", "-", "-", "--psm", "11", "tsv"], input=file.getvalue(), capture_output=True, check=True).stdout
    lines = {}
    for row in table.decode(errors="replace").splitlines()[1:]:
        part = row.split("\t")
        text = part[11].strip(" .:|_").lower() if len(part) > 11 else ""
        if text:
            x, y, w, h = map(int, part[6:10])
            lines.setdefault(tuple(part[2:5]), []).append((text, (x + w / 2) / 2, (y + h / 2) / 2))
    return list(lines.values())


def find(phrase, near=None):
    """Where a phrase is on the screen: the one nearest a place, or else the highest."""
    wanted, found = phrase.lower().split(), []
    for line in words():
        for i in range(len(line) - len(wanted) + 1):
            part = line[i:i + len(wanted)]
            if [p[0] for p in part] == wanted:
                found.append((sum(p[1] for p in part) / len(part), part[0][2]))
    if not found:
        return None
    return min(found, key=lambda p: p[1] if near is None else np.hypot(p[0] - near[0], p[1] - near[1]))


def wait(what, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if (got := what()) is not None:
            return got
        time.sleep(0.02)
    return None


def do(*args):
    subprocess.run(["xdotool", *map(str, args)], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def click(at, *keys):
    do("mousemove", round(at[0]), round(at[1]))
    for key in keys:
        do("keydown", key)
    do("click", 1)
    for key in reversed(keys):
        do("keyup", key)


def write(text):
    do("type", "--delay", 20, text)
    do("key", "Return")
