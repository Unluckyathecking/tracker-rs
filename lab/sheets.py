"""Small crops of free clips, to look at once: sheets.py <clips> <notes> <results>."""
import subprocess
import sys
from pathlib import Path

import numpy as np

here, clips, notes, results = Path(__file__).parent, *map(Path, sys.argv[1:4])
source = (here / "real_clips" / "score.py").read_text().split("what, which, first")[0]
TILE = 200


def pictures(clip, wanted):
    pick = "+".join(f"eq(n\\,{n})" for n in wanted)
    raw = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(clip), "-vf", f"select={pick}", "-fps_mode", "passthrough",
                          "-f", "image2pipe", "-c:v", "ppm", "-"], check=True, capture_output=True, timeout=300).stdout
    found, at = {}, 0
    for n in wanted:
        if at >= len(raw):
            break
        head = raw[at:].split(b"\n", 3)[:3]
        w, h = map(int, head[1].split())
        at += sum(map(len, head)) + 3
        found[n] = np.frombuffer(raw, np.uint8, 3 * w * h, at).reshape(h, w, 3)
        at += 3 * w * h
    return found


def tile(picture, x, y, half, rings):
    steps = (np.arange(TILE) + 0.5) * 2 * half / TILE - half
    xx, yy = np.meshgrid(x + steps, y + steps)
    inside = (xx >= 0) & (yy >= 0) & (xx < picture.shape[1]) & (yy < picture.shape[0])
    out = np.zeros((TILE, TILE, 3), np.uint8)
    out[inside] = picture[yy[inside].astype(int), xx[inside].astype(int)]
    for (cx, cy, r), colour in rings:
        out[np.abs(np.hypot(xx - cx, yy - cy) - r) < half / TILE * 1.2] = colour
    out[-2:], out[:, -2:] = 255, 255
    return out


def sheet(name, lines):
    wide = max(map(len, lines))
    blank = np.zeros((TILE, TILE, 3), np.uint8)
    whole = np.concatenate([np.concatenate(line + [blank] * (wide - len(line)), 1) for line in lines])
    subprocess.run(["ffmpeg", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{whole.shape[1]}x{whole.shape[0]}", "-i", "-",
                    str(results / f"{name}.png")], input=whole.tobytes(), check=True)


tools = {"__file__": str(here / "real_clips" / "score.py")}
exec(source, tools)
rows, places = tools["rows"], tools["places"]


def ours(trial):
    path = results / f"{trial}.csv"
    return {int(r["frame"]): (float(r["x"]), float(r["y"]), float(r["radius"])) for r in rows(path) if not r["missed"]} if path.exists() else {}


# The true place in each picture. Magenta is where ours was, if anywhere.
lines = []
for name in ("a-slr-04", "a-slr-07", "a-phone-03", "a-phone-05", "a-phone-07", "a-phone-09", "a-phone-10"):
    known, found = places(name, notes), ours(f"{name}-chosen")
    seen = pictures(next(clips.glob(f"{name}.m*")), sorted(known))
    lines.append([tile(seen[n], *known[n], 50, [(found[n], (255, 0, 255))] if n in found else []) for n in sorted(seen)])
sheet("drops-1", lines[:4])
sheet("drops-2", lines[4:])
lines = []
for name in ("b-slid-low-01", "b-slid-low-04", "b-slid-low-05", "b-slid-mid-01", "b-slid-mid-04", "b-slid-mid-05", "b-slid-high-04"):
    known, found = places(name, notes), ours(f"{name}-sized")
    frames = [n for n in sorted(found) if n in known]
    frames = [frames[round(i * (len(frames) - 1) / 6)] for i in range(7)]
    seen = pictures(clips / f"{name}-video.mp4", sorted(set(frames)))
    lines.append([tile(seen[n], *found[n][:2], 120, [(found[n], (255, 0, 255)), ((*known[n], 6), (0, 255, 0))]) for n in sorted(seen)])
sheet("block-1", lines[:4])
sheet("block-2", lines[4:])
