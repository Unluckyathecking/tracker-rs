"""Enlarge the clip round the saved marks at the start, middle, fastest place and end.

    crops.py KIND CLIP PROJECT FOLDER

Each picture shows the same piece twice, without and with the mark.
"""
import json
import sys
from pathlib import Path

import cv2
import numpy as np

kind, clip, project, out = sys.argv[1], *map(Path, sys.argv[2:5])
marks = {int(f): m for f, m in json.loads(project.read_text())["objects"][0]["marks"].items()}
order = sorted(marks)
where = {f: np.array([marks[f]["pixel"]["x"], marks[f]["pixel"]["y"]]) for f in order}
step = {b: np.hypot(*(where[b] - where[a])) / (b - a) for a, b in zip(order, order[1:])}
middle = order[len(order) // 2]
wanted = {"start": order[0], "second": order[1], "middle": middle, "fastest": max(step, key=step.get), "end": order[-1]}
if len(order) <= 40:
    wanted |= {f"all-{f}": f for f in order}

video = cv2.VideoCapture(str(clip))
frame = -1
pictures = {}
while frame < max(wanted.values()):
    read, picture = video.read()
    if not read:
        break
    frame += 1
    if frame in wanted.values():
        pictures[frame] = picture
for name, f in wanted.items():
    if f not in pictures:
        print("  a frame could not be read")
        continue
    x, y = where[f]
    radius = marks[f].get("radius") or 0
    half = max(30, round(2 * radius))
    zoom = 480 / (2 * half)
    # The middle of a pixel is a whole number here and in the window's marks.
    turn = np.array([[zoom, 0, 240 - x * zoom], [0, zoom, 240 - y * zoom]])
    plain = cv2.warpAffine(pictures[f], turn, (480, 480), flags=cv2.INTER_NEAREST if zoom > 3 else cv2.INTER_LINEAR)
    marked = plain.copy()
    cv2.line(marked, (240, 220), (240, 260), (255, 0, 255), 1)
    cv2.line(marked, (220, 240), (260, 240), (255, 0, 255), 1)
    cv2.circle(marked, (240, 240), round(radius * zoom), (255, 0, 255), 1)
    both = np.hstack([plain, marked])
    cv2.putText(both, f"{name} f{f} x{x:.1f} y{y:.1f} r{radius:.1f} zoom {zoom:.1f}", (6, 16), 0, 0.5, (0, 0, 255), 1)
    cv2.imwrite(str(out / f"crop-{kind}-{name}.png"), both)
