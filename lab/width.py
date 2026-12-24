"""Size of the object along and across its path, frame by frame: width.py <clips> <notes>.

A moving edge is smeared, but an edge that runs along the path is not, so the width across
the path is the one to trust. Free clips only.
"""
import sys
from pathlib import Path

import numpy as np

from film import at, pictures

here = Path(__file__).parent
tools = {"__file__": str(here / "real_clips" / "score.py")}
exec((here / "real_clips" / "score.py").read_text().split("what, which, first")[0], tools)
clips, notes = map(Path, sys.argv[1:3])
ANGLES = np.radians(np.arange(0, 360, 4))


def outline(grey, x, y, r, u, sign):
    """Half widths along u and across it, from the steepest edge in every direction."""
    v = np.array([-u[1], u[0]])
    step = r / 80
    reach = np.arange(0.72 * r, 1.45 * r, step)
    d = np.cos(ANGLES)[:, None] * u + np.sin(ANGLES)[:, None] * v
    for _ in range(3):
        rays = at(grey, x + d[:, :1] * reach, y + d[:, 1:] * reach)
        k = max(1, round(1.0 / step))
        soft = np.apply_along_axis(lambda s: np.convolve(np.pad(s, k, mode="edge"), np.ones(2 * k + 1) / (2 * k + 1), "valid"), 1, rays)
        slope = soft[:, 2 * k:] - soft[:, :-2 * k]
        slope = np.abs(slope) if sign == 0 else sign * slope
        best = slope.argmax(1)
        edge, strong = reach[best + k], slope.max(1)
        px, py = edge * np.cos(ANGLES), edge * np.sin(ANGLES)
        keep = strong > 0.35 * np.median(strong)
        for _ in range(12):
            # (px-p)^2/a^2 + (py-q)^2/b^2 = 1, linear in its coefficients.
            A = np.c_[px**2, py**2, px, py][keep]
            c = np.linalg.lstsq(A, np.ones(len(A)), rcond=None)[0]
            p, q = -c[2] / 2 / c[0], -c[3] / 2 / c[1]
            whole = 1 + c[0] * p * p + c[1] * q * q
            if c[0] <= 0 or c[1] <= 0:
                return None
            a, b = (whole / c[0]) ** 0.5, (whole / c[1]) ** 0.5
            off = np.abs(np.hypot((px - p) / a, (py - q) / b) - 1)
            keep = off < max(0.03, 2.5 * np.median(off[keep]))
        x, y = np.array([x, y]) + p * u + q * v
    return a, b, x, y, int(keep.sum()), float(np.median(off[keep]))


def grey(picture):
    return picture.astype(np.float32) @ np.array([0.3, 0.59, 0.11], np.float32)


for name in [f"a-slr-{n:02}" for n in (2, 3, 4, 7, 9, 10)] + [f"a-phone-{n:02}" for n in (2, 3, 5, 7, 9, 10)]:
    known = tools["places"](name, notes)
    seen = pictures(next(clips.glob(f"{name}.m*")), known)
    u = np.array([1.0, 0.0] if "slr" in name else [0.0, 1.0])
    told = []
    for n in sorted(seen):
        x, y = known[n]
        g = grey(seen[n])
        inside = 25 < x < g.shape[1] - 25 and 25 < y < g.shape[0] - 25
        got = outline(g, x + 0.5, y + 0.5, 19.5, u, 1) if inside else None
        told.append(f"{x if 'slr' in name else y:.0f}:{got[0]:.1f}/{got[1]:.1f}({got[4]})" if got and got[4] >= 25 else f"{x if 'slr' in name else y:.0f}:-")
    print(f"LAB WIDTH {name} place:along/across(edges)", " ".join(told))

for name in ("b-pend-45-01", "b-pend-45-02", "b-pend-45-03", "b-pend-90-03", "b-pend-90-04", "b-pend-150-03", "b-pend-150-04", "b-pend-150-05"):
    path = {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in tools["rows"](notes / f"{name}-outline.csv") if r["x"] and r["at_edge"] == "0"}
    frames = [n for n in sorted(path) if n - 1 in path and n + 1 in path]
    frames = frames[:: max(1, len(frames) // 90)]
    seen, masks = pictures(clips / f"{name}-video.mp4", frames), pictures(clips / f"{name}-masks.mp4", frames)
    rows = []
    for n in frames:
        go = np.subtract(path[n + 1], path[n - 1])
        speed = np.hypot(*go) / 2
        u = go / np.hypot(*go) if speed > 6 else np.array([1.0, 0.0])
        got = outline(grey(seen[n]), *path[n], 115.0, u, 0)
        share = masks[n][:, :, 0] > 127
        yy, xx = np.nonzero(share)
        along, across = xx * u[0] + yy * u[1], -xx * u[1] + yy * u[0]
        # The widest chords, trimmed of single stray points.
        wide = [np.diff(np.percentile(q, [0.5, 99.5]))[0] / 2 for q in (along, across)]
        rows.append((path[n][0], speed, *(got[:2] if got and got[4] >= 40 else (np.nan, np.nan)), *wide))
    rows = np.array(rows)
    print(f"LAB WIDTH {name} place: along/across from the picture, along/across from the dataset's outline, speed")
    for low in range(100, 1800, 240):
        some = rows[(rows[:, 0] >= low) & (rows[:, 0] < low + 240)]
        if len(some) > 2:
            m = np.nanmedian(some, 0)
            print(f"LAB WIDTH   {m[0]:6.0f}: {m[2]:.1f}/{m[3]:.1f}  {m[4]:.1f}/{m[5]:.1f}  {m[1]:.0f} px  n {len(some)}")
