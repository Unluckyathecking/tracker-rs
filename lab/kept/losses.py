"""Kept from an earlier lab, and not run here. Free clips only.

Sheets of small crops about where each object is known to be, and what changed there.

`mark-*.png` show no result of ours, so that places can be marked by hand.
`loss-*.png` show pictures refused while the object was in view. `a-look.csv` has the
blur, contrast and likeness to the clicked picture of each dropped ball.
"""
import csv
import subprocess
import sys
from pathlib import Path

import numpy as np

here, clips, notes, results = Path(__file__).parent.parent / "real_clips", *map(Path, sys.argv[1:4])
tools = {"__file__": str(here / "score.py")}
exec((here / "score.py").read_text().split("what, which, first")[0], tools)
FREE = set(tools["clips"]("free"))
TILE = 300


def rows(path):
    with open(path) as f:
        return list(csv.DictReader(f))


def pictures(clip, wanted):
    wanted = sorted(set(wanted))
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


def light(picture):
    return picture @ np.array([0.2126, 0.7152, 0.0722])


def cut(picture, x, y, half):
    """A square about a place, black beyond the picture."""
    out = np.zeros((2 * half, 2 * half, *picture.shape[2:]), picture.dtype)
    x, y = round(x), round(y)
    top, left = max(0, half - y), max(0, half - x)
    part = picture[max(0, y - half):y + half, max(0, x - half):x + half]
    out[top:top + part.shape[0], left:left + part.shape[1]] = part
    return out


def tile(picture, x, y, half):
    """Enlarged, with ticks 10 pixels apart along the edges and at the middle of each side."""
    index = np.arange(TILE) * 2 * half // TILE
    out = cut(picture, x, y, half)[index][:, index].copy()
    for step in range(0, 2 * half + 1, 10):
        at = min(TILE - 1, step * TILE // (2 * half))
        long = 22 if step == half else 12 if (step - half) % 50 == 0 else 6
        out[at, :long] = out[at, -long:] = out[:long, at] = out[-long:, at] = (255, 0, 255)
    out[-1:, :], out[:, -1:] = 255, 255
    return out


def sheet(name, lines):
    wide = max(len(line) for line in lines)
    blank = np.zeros((TILE, TILE, 3), np.uint8)
    whole = np.concatenate([np.concatenate(line + [blank] * (wide - len(line)), 1) for line in lines])
    subprocess.run(["ffmpeg", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{whole.shape[1]}x{whole.shape[0]}", "-i", "-",
                    str(notes / f"{name}.png")], input=whole.tobytes(), check=True)


def sheets(kind, lines, each=5):
    for i in range(0, len(lines), each):
        sheet(f"{kind}-{i // each + 1}", lines[i:i + each])


def spread(values, n):
    return [values[round(i * (len(values) - 1) / (n - 1))] for i in range(n)]


def width(difference, x, y, dx, dy):
    """How long the object is through its middle along a direction, at half its contrast."""
    along = np.arange(-90, 91)
    side = np.arange(-4, 5)[:, None]
    px = np.clip(np.rint(x + along * dx - side * dy).astype(int), 0, difference.shape[1] - 1)
    py = np.clip(np.rint(y + along * dy + side * dx).astype(int), 0, difference.shape[0] - 1)
    line = difference[py, px].mean(0)
    high = line > 0.5 * np.median(line[80:101])
    return sum(next((i for i, on in enumerate(half) if not on), 90) for half in (high[90:], high[90::-1])) - 1


def likeness(first, picture, x, y, radius):
    yy, xx = np.mgrid[-radius:radius, -radius:radius] + 0.5
    disc = np.hypot(xx, yy) < radius
    model = first[disc] - first[disc].mean()
    best = -1.0
    for oy in range(-8, 9):
        for ox in range(-8, 9):
            there = cut(picture, x + ox, y + oy, radius)[disc]
            there = there - there.mean()
            best = max(best, float(model @ there / (np.linalg.norm(model) * np.linalg.norm(there) + 1e-9)))
    return best


def refused(name):
    text = results / f"{name}-sized.csv"
    if text.exists():
        return [int(r["frame"]) for r in rows(text) if r["missed"]]
    return None


def dropped():
    known = {}
    for r in rows(here / "a-places.csv"):
        known.setdefault(r["name"], []).append((int(r["frame"]), float(r["x"]), float(r["y"])))
    marks, losses, look = [], [], ["name,frame,step,along,across,contrast,red,likeness"]
    for name, places in known.items():
        if name not in FREE:
            continue
        clip = next(clips.glob(f"{name}.m*"))
        seen = pictures(clip, [p[0] for p in places])
        grey = {n: light(p) for n, p in seen.items()}
        empty = np.median(np.stack(list(grey.values())), 0)
        first = cut(grey[places[0][0]], *places[0][1:], 17)
        for before, now in zip([places[0], *places], places):
            n, x, y = now
            dx, dy = x - before[1], y - before[2]
            step = float(np.hypot(dx, dy))
            dx, dy = (dx / step, dy / step) if step else (1.0, 0.0)
            change = np.abs(grey[n] - empty)
            red = cut(seen[n].astype(int), x, y, 20)
            look.append(f"{name},{n},{step:.0f},{width(change, x, y, dx, dy)},{width(change, x, y, -dy, dx)},{np.median(cut(change, x, y, 12)):.0f},"
                        f"{100 * np.mean(red[..., 0] - red[..., 1] > 60):.0f},{likeness(first, grey[n], x, y, 17):.2f}")
        marks.append([tile(seen[n], x, y, 50) for n, x, y in spread(places, 4)])
        lost = refused(name)
        shown = [p for p in places if lost is None or p[0] in lost][:5]
        if lost is None or shown:
            losses.append([tile(seen[places[0][0]], *places[0][1:], 50)] + [tile(seen[n], x, y, 50) for n, x, y in shown])
    (notes / "a-look.csv").write_text("\n".join(look) + "\n")
    sheets("mark-a", marks)
    sheets("loss-a", losses)


def outlined():
    marks, losses = {"pend": [], "slid": []}, {"pend": [], "slid": []}
    for path in sorted(notes.glob("b-*-outline.csv")):
        name = path.name.removesuffix("-outline.csv")
        if name not in FREE:
            continue
        kind, half = name[2:6], 150 if "pend" in name else 120
        whole = [(int(r["frame"]), float(r["x"]), float(r["y"])) for r in rows(path) if r["at_edge"] == "0"]
        lost = refused(name) or []
        shown = [p for p in whole if p[0] in lost][:4]
        chosen = spread(whole[1:], 4)
        before = [p for p in whole if shown and p[0] == shown[0][0] - 1]
        seen = pictures(clips / f"{name}-video.mp4", [p[0] for p in chosen + shown + before])
        marks[kind].append([tile(seen[n], x, y, half) for n, x, y in chosen])
        if shown:
            losses[kind].append([tile(seen[n], x, y, half) for n, x, y in before + shown])
    for kind in marks:
        sheets(f"mark-{kind}", marks[kind])
        if losses[kind]:
            sheets(f"loss-{kind}", losses[kind])


def fixed(kind, clip, frames, x, y, half):
    seen = pictures(clips / clip, frames)
    line = [tile(seen[n], x, y, half) for n in frames]
    sheet(kind, [line[i:i + 4] for i in range(0, len(line), 4)])


dropped()
outlined()
fixed("mark-e", "e.webm", [1704, 1706, 1709, 1711, 1714, 1720, 1726, 1740], 860, 600, 320)
swing = {int(r["frame"]): r for r in rows(notes / "b-pend-45-02-outline.csv")}
around = pictures(clips / "b-pend-45-02-video.mp4", range(330, 344))
sheet("loss-swing", [[tile(around[n], float(swing[n]["x"]), float(swing[n]["y"]), 150) for n in range(a, a + 7)] for a in (330, 337)])
