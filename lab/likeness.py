"""What makes the ball look unlike the clicked one: likeness.py <clips> <notes>.

Paste the clicked ball on the empty scene at each later place, still or smeared, and
compare with the clicked one as the tracker does. What is left is glow and lighting.
"""
import sys
from pathlib import Path

import numpy as np

from film import at, pictures, size

here = Path(__file__).parent
tools = {"__file__": str(here / "real_clips" / "score.py")}
exec((here / "real_clips" / "score.py").read_text().split("what, which, first")[0], tools)
clips, notes = map(Path, sys.argv[1:3])
CLICK = {"a-slr-04": 188, "a-slr-07": 168, "a-slr-10": 129, "a-phone-03": 19, "a-phone-05": 8, "a-phone-07": 8, "a-phone-09": 10, "a-phone-10": 10}
R = 20.0
yy, xx = np.mgrid[-30:31, -30:31].astype(np.float32)
disc = np.hypot(xx, yy) <= R
LUMA = np.array([0.3, 0.59, 0.11], np.float32)


def like(a, b):
    a, b = a - a.mean(), b - b.mean()
    return float((a * b).sum() / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-6))


def best(first, picture, x, y):
    """Highest likeness over small shifts and sizes, as the tracker looks for it."""
    top = -1.0
    for s in (0.85, 0.9, 0.95, 1.0, 1.05):
        for dx in np.arange(-4, 4.1, 1):
            for dy in np.arange(-4, 4.1, 1):
                top = max(top, like(first, at(picture, x + dx + s * xx[disc], y + dy + s * yy[disc])))
    return top


for name, click in CLICK.items():
    path = next(clips.glob(f"{name}.m*"))
    known = tools["places"](name, notes)
    many = int(size(path)[2]["nb_frames"])
    clear = [n for n in np.linspace(0, many - 1, 25).astype(int) if n < click - 12 or n > max(known) + 12]
    seen, empty = pictures(path, known), pictures(path, clear)
    empty = np.median(np.stack(list(empty.values())), 0).astype(np.float32)
    u = np.array([1.0, 0.0]) if "slr" in name else np.array([0.0, 1.0])
    x0, y0 = known[click]
    first = seen[click].astype(np.float32)
    ball = np.stack([at(first[:, :, c], x0 + xx, y0 + yy) for c in range(3)], -1)
    matte = np.clip(R - np.hypot(xx, yy), 0, 1)
    print(f"LAB LIKE {name} frame: seen, blue only | pasted still, pasted smeared (smear px), {len(clear)} empty pictures")
    told = []
    for n in sorted(known):
        if n <= click:
            continue
        x, y = known[n]
        real = seen[n].astype(np.float32)
        if not (32 < x < real.shape[1] - 32 and 32 < y < real.shape[0] - 32):
            continue
        behind = np.stack([at(empty[:, :, c], x + xx, y + yy) for c in range(3)], -1)
        tried = []
        for smear in range(0, 25, 3):
            total = np.zeros_like(ball)
            parts = np.linspace(-smear / 2, smear / 2, smear + 1)
            for s in parts:
                m = at(matte, 30 + xx - s * u[0], 30 + yy - s * u[1])[..., None]
                b = np.stack([at(ball[:, :, c], 30 + xx - s * u[0], 30 + yy - s * u[1]) for c in range(3)], -1)
                total += m * b + (1 - m) * behind
            made = total / len(parts)
            tried.append((best((made @ LUMA)[disc], real @ LUMA, x, y), smear, made))
        fit, smear, made = max(tried, key=lambda t: t[0])
        flat = (ball @ LUMA)[disc]
        whole = lambda p: best(flat, p @ LUMA, 30.0, 30.0)
        told.append(f"{n}: {best(flat, real @ LUMA, x, y):.2f}, {best(ball[:, :, 2][disc], real[:, :, 2], x, y):.2f} | "
                    f"{whole(tried[0][2]):.2f}, {whole(made):.2f} ({smear}, fits {fit:.2f})")
    for line in told:
        print("LAB LIKE  ", line)
