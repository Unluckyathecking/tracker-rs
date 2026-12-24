"""Enlarged pictures of the object in every frame that is clicked, to mark it by hand or to
check the outline that came with the film. Nothing here runs the tracker.

    pictures.py CLIPS FOLDER
"""
import sys
from pathlib import Path

import cv2
import numpy as np

import films

clips, out = Path(sys.argv[1]), Path(sys.argv[2])
seen = set()
for film in films.FILMS:
    name = film["name"]
    frames = films.chosen(film, clips)
    shown = films.pictures(clips / film["file"], frames)
    masks = films.pictures(clips / f"{name}-mask.mp4", frames, "gray") if film["mask"] else {}
    places = films.places(name)
    parts = []
    for f in frames:
        picture = shown[f]
        if f in masks:
            ys, xs = np.nonzero(masks[f] > 127)
            x, y, across = xs.mean(), ys.mean(), 420
        elif f in places:
            (x, y), across = places[f], 160
        else:
            x, y, across = films.E_FRAMES[f], 800, 700
        zoom = 640 / across
        turn = np.array([[zoom, 0, 320 - x * zoom], [0, zoom, 320 - y * zoom]])
        part = cv2.warpAffine(picture, turn, (640, 640), flags=cv2.INTER_NEAREST if zoom > 2 else cv2.INTER_LINEAR)
        if f in masks:
            edge = cv2.warpAffine((masks[f] > 127).astype(np.uint8), turn, (640, 640), flags=cv2.INTER_NEAREST)
            cv2.drawContours(part, cv2.findContours(edge, cv2.RETR_LIST, cv2.CHAIN_APPROX_NONE)[0], -1, (255, 0, 255), 1)
        # A tick every 10 pixels of the film, numbered every 20 or more.
        step = 10 if across < 300 else 50
        for v in range(int(x - across / 2) // step * step, int(x + across / 2) + 1, step):
            at = round(320 + (v - x) * zoom)
            cv2.line(part, (at, 628), (at, 640), (0, 0, 255), 1)
            if v // step % 2 == 0:
                cv2.putText(part, str(v), (at - 14, 624), 0, 0.4, (0, 0, 255), 1)
        for v in range(int(y - across / 2) // step * step, int(y + across / 2) + 1, step):
            at = round(320 + (v - y) * zoom)
            cv2.line(part, (0, at), (12, at), (0, 0, 255), 1)
            if v // step % 2 == 0:
                cv2.putText(part, str(v), (14, at + 4), 0, 0.4, (0, 0, 255), 1)
        cv2.putText(part, f"{name} f{f} {picture.shape[1]}x{picture.shape[0]}", (60, 16), 0, 0.5, (0, 0, 255), 1)
        parts.append(part)
    cv2.imwrite(str(out / f"{name}.png"), np.hstack(parts))
    view = name.rsplit("-", 1)[0]
    if view not in seen:
        seen.add(view)
        whole = shown[frames[0]]
        shrink = 960 / max(whole.shape[:2])
        cv2.imwrite(str(out / f"whole-{view}.jpg"), cv2.resize(whole, None, fx=shrink, fy=shrink, interpolation=cv2.INTER_AREA))
    print("pictures made")
