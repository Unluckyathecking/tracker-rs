"""Reads the screen: its words, where a clip's picture is, and when it stops changing."""
import io
import subprocess
import time

import numpy as np
from PIL import Image, ImageGrab
from scipy import ndimage


def grab():
    return np.asarray(ImageGrab.grab(xdisplay="").convert("RGB"))


def read(picture, zoom=2, mode=11):
    """Lines of words, each word with its box on the screen."""
    grey = Image.fromarray(picture).convert("L")
    grey = grey.resize((zoom * grey.width, zoom * grey.height), Image.Resampling.LANCZOS)
    file = io.BytesIO()
    grey.save(file, "PNG")
    table = subprocess.run(["tesseract", "-", "-", "--psm", str(mode), "tsv"], input=file.getvalue(), capture_output=True, check=True).stdout
    lines = {}
    for row in table.decode(errors="replace").splitlines()[1:]:
        part = row.split("\t")
        if len(part) > 11 and part[11].strip():
            x, y, w, h = (int(v) / zoom for v in part[6:10])
            lines.setdefault(tuple(part[2:5]), []).append((part[11].strip(), x, y, w, h))
    return list(lines.values())


def said(picture=None):
    picture = grab() if picture is None else picture
    return "\n".join(" ".join(w[0] for w in line) for line in read(picture) + buttons(picture))


def plain(word):
    return "".join(c for c in word.lower() if c.isalnum())


def buttons(picture):
    """The words on the coloured buttons, whose dark letters are lost in the whole picture."""
    red, green, blue = (picture[..., i].astype(int) for i in range(3))
    spots, _ = ndimage.label((green > red + 60) & (blue > red + 60) & (green > 120))
    lines = []
    for down, across in ndimage.find_objects(spots):
        if down.stop - down.start < 20 or across.stop - across.start < 30:
            continue
        inside = picture[down.start + 4:down.stop - 4, across.start + 4:across.stop - 4]
        for line in read(np.pad(inside, ((12, 12), (12, 12), (0, 0)), "edge"), 3, 7):
            lines.append([(w, x + across.start - 8, y + down.start - 8, wide, high) for w, x, y, wide, high in line])
    return lines


def places(line, wanted):
    """Where the words stand in a line. Two words read as one still count."""
    for i in range(len(line)):
        so_far = ""
        for j in range(i, len(line)):
            so_far += plain(line[j][0])
            if so_far == wanted:
                left, right = line[i][1], line[j][1] + line[j][3]
                yield (left + right) / 2, line[i][2] + line[i][4] / 2
            if not wanted.startswith(so_far):
                break


def find(phrase, picture=None):
    """The middle of the highest place where a phrase stands, or None."""
    picture = grab() if picture is None else picture
    wanted = "".join(plain(w) for w in phrase.split())
    for seen in (lambda: read(picture, 2) + buttons(picture), lambda: read(picture, 3), lambda: read(255 - picture, 2)):
        found = [at for line in seen() for at in places(line, wanted)]
        if found:
            return min(found, key=lambda p: p[1])
    return None


def frame_shown(last):
    """The frame on show, from where the handle stands on the tape under the picture."""
    band = grab()[731:739, 118:1168].astype(int)
    orange = (band[..., 0] > 200) & (abs(band[..., 1] - 165) < 40) & (band[..., 2] < 110)
    across = np.nonzero(orange)[1]
    return None if across.size == 0 else (across.mean() + 118 - 128) / (1155.5 - 128) * last


def wait_for(*phrases, seconds=30):
    """Which phrase came, where it is, and how long it took."""
    began = time.monotonic()
    while True:
        taken = time.monotonic()
        picture = grab()
        for phrase in phrases:
            if at := find(phrase, picture):
                return phrase, at, taken - began
        if time.monotonic() - began > seconds:
            return None, None, seconds


def settle(before, quiet=0.8, seconds=20):
    """Seconds until the first change of the screen, and until the last."""
    began, last, first, changed = time.monotonic(), before.astype(int), None, 0.0
    while (now := time.monotonic() - began) < seconds and now - changed < quiet:
        screen = grab().astype(int)
        if (np.abs(screen - last).max(axis=2) > 12).mean() > 0.0004:
            changed = time.monotonic() - began
            first = changed if first is None else first
            last = screen
        time.sleep(0.02)
    return first, changed


def picture_place(size):
    """Left, top and size on the screen of each of the clip's pixels, as the window fits it.

    For a window that fills 1366 by 768. The strip above the graph is lighter.
    """
    has_graph = int(grab()[118, 1000].sum()) > 55
    left, right, top, bottom = 6, 677 if has_graph else 1360, 122, 722
    scale = min((right - left) / size[0], (bottom - top) / size[1])
    return (left + right - size[0] * scale) / 2, (top + bottom - size[1] * scale) / 2, scale, has_graph
