"""What inside the circle holds the tracker in place: parts.py <clips> <notes> <results> <trial> <frames>.

Cuts the circle of the last find into nine parts, and finds how far each went along the
path to the next picture. The dataset's outline says which parts are the object's.
"""
import csv
import subprocess
import sys
from pathlib import Path

import numpy as np

clips, notes, results = map(Path, sys.argv[1:4])
trial, most = sys.argv[4], int(sys.argv[5])
name = trial.removesuffix("-sized")
W, H = 1920, 1080


def rows(path):
    with open(path) as f:
        return list(csv.DictReader(f))


def grey(what, first, last):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(clips / f"{name}-{what}.mp4"), "-vf",
                          f"select=between(n\\,{first}\\,{last}),scale={W}:{H},format=gray", "-fps_mode", "passthrough", "-f", "rawvideo", "-"],
                         check=True, capture_output=True, timeout=300).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, H, W).astype(np.float32)


def at(picture, x, y):
    x, y = np.clip(x, 0, W - 1.01), np.clip(y, 0, H - 1.01)
    i, j = x.astype(int), y.astype(int)
    a, b = x - i, y - j
    return (picture[j, i] * (1 - a) + picture[j, i + 1] * a) * (1 - b) + (picture[j + 1, i] * (1 - a) + picture[j + 1, i + 1] * a) * b


found = {int(r["frame"]): (float(r["x"]), float(r["y"]), float(r["radius"])) for r in rows(results / f"{trial}.csv") if not r["missed"]}
outline = {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in rows(notes / f"{name}-outline.csv") if r["x"]}
start = min(found)
frames = [n for n in range(start, start + most) if n in found]
last = frames[-1]
pictures, masks = grey("video", start, last), grey("masks", start, last)
far = max((n for n in outline if n <= last + 15), default=last)
print(f"PART {trial}")
for n in frames:
    x, y, r = found[n]
    picture, mask = pictures[n - start], masks[n - start] > 60
    if n + 1 not in outline or n not in outline or n - start + 1 >= len(pictures):
        continue
    ahead = np.subtract(outline[min(n + 12, max(outline))], outline[n])
    u = ahead / np.hypot(*ahead) if np.hypot(*ahead) > 3 else np.array([1.0, 0.0])
    went = float(np.subtract(outline[n + 1], outline[n]) @ u)
    ours = float(np.subtract(found[n + 1][:2], (x, y)) @ u) if n + 1 in found else float("nan")
    # What pins a place along the path: the change of brightness that way.
    yy, xx = np.mgrid[-r:r + 1, -r:r + 1]
    disc = np.hypot(xx, yy) < r
    px, py = x + xx[disc], y + yy[disc]
    slope = (at(picture, px + u[0], py + u[1]) - at(picture, px - u[0], py - u[1])) ** 2
    near = np.zeros(len(px), bool)
    for dx, dy in ((0, 0), (4, 0), (-4, 0), (0, 4), (0, -4)):
        near |= mask[np.clip(np.rint(py + dy).astype(int), 0, H - 1), np.clip(np.rint(px + dx).astype(int), 0, W - 1)]
    held = 100 * slope[~near].sum() / slope.sum()
    told, half = [], r / 3
    for row in (-1, 0, 1):
        for col in (-1, 0, 1):
            cx, cy = x + col * 0.62 * r, y + row * 0.62 * r
            gy, gx = np.mgrid[-half:half + 1, -half:half + 1]
            before = at(picture, cx + gx, cy + gy)
            before = before - before.mean()
            size = np.linalg.norm(before)
            scores = []
            for s in np.arange(-6, 25):
                now = at(pictures[n + 1 - start], cx + gx + s * u[0], cy + gy + s * u[1])
                now = now - now.mean()
                scores.append(float((before * now).sum() / (size * np.linalg.norm(now) + 1e-6)))
            best = int(np.argmax(scores))
            sure = scores[best] - np.median(scores) > 0.15 and size / before.shape[0] > 2
            inside = mask[int(np.clip(cy, 0, H - 1)), int(np.clip(cx, 0, W - 1))]
            told.append(f"{'o' if inside else 's'}{best - 6:+d}" if sure else ("o?" if inside else "s?"))
    print(f"PART {n:4} object went {went:5.1f}, ours {ours:5.1f}, off {np.hypot(*np.subtract((x, y), outline[n])):5.1f}; "
          f"outside the outline: {100 * (~near).mean():3.0f} % of the circle, {held:3.0f} % of what pins it; parts {' '.join(told)}")
