"""The free drops with one cause taken away: films.py <clips> <notes> <folder>.

The ball of each real picture is cut out and put back at the same place: as it was, without
the red light of the gate, with the shape it had when clicked, or both. The first shows
that cutting it out changes nothing. All free clips.
"""
import subprocess
import sys
from pathlib import Path

import numpy as np

from film import at, pictures, size

here = Path(__file__).parent
tools = {"__file__": str(here / "real_clips" / "score.py")}
exec((here / "real_clips" / "score.py").read_text().split("what, which, first")[0], tools)
clips, notes, out = map(Path, sys.argv[1:4])
CLICK = {"a-slr-02": 236, "a-slr-03": 183, "a-slr-04": 188, "a-slr-07": 168, "a-slr-09": 172, "a-slr-10": 129,
         "a-phone-02": 16, "a-phone-03": 19, "a-phone-05": 8, "a-phone-07": 8, "a-phone-09": 10, "a-phone-10": 10}
# Place along the fall, then half width along it and across it, read off the last run of width.py.
SHAPE = {"slr": ([100, 450, 800, 1100, 1330, 1530, 1700, 1820], [21.4, 21.4, 19.0, 19.1, 18.7, 19.5, 19.9, 20.2], [19.4] * 8),
         "phone": ([80, 200, 330, 490, 670, 880, 1100, 1360, 1640, 1840], [26.0, 24.2, 22.5, 20.7, 18.7, 17.8, 18.6, 21.5, 23.2, 24.5], [19.4] * 10)}
yy, xx = np.mgrid[-44:45, -44:45].astype(np.float32)


def paste(behind, ball, shape, u, smear):
    """The ball at the middle of a piece of the scene. `shape` is its size along and across, now and when clicked."""
    (a, c), (a0, c0) = shape
    along, across = xx * u[0] + yy * u[1], xx * u[1] + yy * u[0]
    parts = np.linspace(-smear / 2, smear / 2, max(1, int(round(smear)) + 1)) if smear else [0.0]
    total = np.zeros_like(behind)
    for s in parts:
        p, q = (along - s) * a0 / a, across * c0 / c
        x, y = p * u[0] + q * u[1], p * u[1] + q * u[0]
        cover = np.clip((1 - np.hypot(p / a0, q / c0)) * c0 + 0.5, 0, 1)[..., None]
        seen = np.stack([at(ball[:, :, k], 44 + x, 44 + y) for k in range(3)], -1)
        total += cover * seen + (1 - cover) * behind
    return total / len(parts)


for name, click in CLICK.items():
    path = next(clips.glob(f"{name}.m*"))
    w, h, about = size(path)
    known = {n: p for n, p in tools["places"](name, notes).items() if n >= click}
    last = max(known)
    clear = [n for n in np.linspace(0, int(about["nb_frames"]) - 1, 25).astype(int) if n < click - 12 or n > last + 12]
    seen, bare = pictures(path, range(click, last + 4)), np.stack(list(pictures(path, clear).values()))
    bare = np.median(bare, 0).astype(np.float32)
    kind = "slr" if "slr" in name else "phone"
    u = (1.0, 0.0) if kind == "slr" else (0.0, 1.0)
    shape = lambda n: tuple(float(np.interp(known[n][0 if kind == "slr" else 1], SHAPE[kind][0], SHAPE[kind][k])) for k in (1, 2))
    piece = lambda picture, n: np.stack([at(picture[:, :, k], known[n][0] + xx, known[n][1] + yy) for k in range(3)], -1)
    ball = piece(seen[click].astype(np.float32), click)
    order = sorted(known)
    inside = [n for n in order[1:] if 46 < known[n][0] < w - 46 and 46 < known[n][1] < h - 46]
    real = {n: piece(seen[n].astype(np.float32), n) for n in inside}
    # Red light from the gate adds to the red alone, so red is put back to what it was beside green at the click.
    beside = (ball[:, :, 0] - ball[:, :, 1])[np.hypot(xx, yy) <= 14].mean()

    def plain(p):
        return np.concatenate([p[:, :, 1:2] + beside, p[:, :, 1:]], 2)

    for n in inside:
        disc = np.hypot(xx, yy) <= 14
        extra = (real[n][:, :, 0] - real[n][:, :, 1])[disc] - beside
        print(f"LAB RED {name} {n} place {known[n][0 if kind == 'slr' else 1]:.0f} red over the ball {extra.mean():.0f}, most {np.percentile(extra, 95):.0f}, "
              f"least {np.percentile(extra, 5):.0f}, long {shape(n)[0] / shape(n)[1]:.2f}")
    for variant in ("cut", "unred", "unstretched", "neither"):
        (out / variant).mkdir(exist_ok=True)
        rate = about["r_frame_rate"]
        film = subprocess.Popen(["ffmpeg", "-v", "error", "-nostdin", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", rate, "-i", "-",
                                 "-c:v", "libx264", "-preset", "ultrafast", "-crf", "4", "-pix_fmt", "yuv420p", str(out / variant / path.name)], stdin=subprocess.PIPE)
        for n in range(last + 4):
            picture = bare
            if n in known:
                now = shape(click) if variant in ("unstretched", "neither") else shape(n)
                x, y = (int(round(v)) for v in known[n])
                x0, x1, y0, y1 = max(0, x - 44), min(w, x + 45), max(0, y - 44), min(h, y + 45)
                scene = np.stack([at(bare[:, :, k], x + xx, y + yy) for k in range(3)], -1)
                own = np.stack([at(seen[n][:, :, k].astype(np.float32), known[n][0] + xx, known[n][1] + yy) for k in range(3)], -1)
                put = paste(scene, plain(own) if variant in ("unred", "neither") else own, (now, shape(n)), u, 0.0)
                picture = seen[n].astype(np.float32)
                picture[y0:y1, x0:x1] = put[y0 - y + 44:y1 - y + 44, x0 - x + 44:x1 - x + 44]
            elif n in seen:
                picture = seen[n]
            film.stdin.write(np.clip(np.round(picture), 0, 255).astype(np.uint8).tobytes())
        film.stdin.close()
        assert film.wait() == 0
