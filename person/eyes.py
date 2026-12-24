"""Reads the screen: its words, where a clip's picture is, and when it stops changing."""
import io
import subprocess
import time

import cv2
import numpy as np
from PIL import Image, ImageGrab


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
    return "\n".join(" ".join(w[0] for w in line) for line in read(grab() if picture is None else picture))


def plain(word):
    return "".join(c for c in word.lower() if c.isalnum())


def find(phrase, picture=None):
    """The middle of the highest place where a phrase stands, or None."""
    wanted = [plain(w) for w in phrase.split()]
    picture = grab() if picture is None else picture
    for zoom, seen in ((2, picture), (3, picture), (2, 255 - picture)):
        found = []
        for line in read(seen, zoom):
            for i in range(len(line) - len(wanted) + 1):
                part = line[i:i + len(wanted)]
                if [plain(p[0]) for p in part] == wanted:
                    left, right = part[0][1], part[-1][1] + part[-1][3]
                    found.append(((left + right) / 2, part[0][2] + part[0][4] / 2))
        if found:
            return min(found, key=lambda p: p[1])
    return None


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


def picture_place(clip_picture):
    """Left, top and size on the screen of each of the clip's pixels."""
    screen = cv2.cvtColor(grab(), cv2.COLOR_RGB2GRAY)
    clip = cv2.cvtColor(cv2.imread(str(clip_picture)), cv2.COLOR_BGR2GRAY)

    def score(scale):
        size = (round(clip.shape[1] * scale), round(clip.shape[0] * scale))
        if size[0] > screen.shape[1] or size[1] > screen.shape[0] or min(size) < 60:
            return -1.0, (0, 0)
        _, best, _, at = cv2.minMaxLoc(cv2.matchTemplate(screen, cv2.resize(clip, size, interpolation=cv2.INTER_AREA), cv2.TM_CCOEFF_NORMED))
        return best, at
    top = min(screen.shape[1] / clip.shape[1], screen.shape[0] / clip.shape[0])
    coarse = max(np.arange(0.12, top, 0.01), key=lambda s: score(s)[0])
    best = max(np.arange(coarse - 0.012, coarse + 0.012, 0.0005), key=lambda s: score(s)[0])
    sure, (left, up) = score(best)
    return left, up, float(best), sure
