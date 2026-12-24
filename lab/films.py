"""Films of the free drops with one cause at a time: films.py <clips> <notes> <folder>.

The ball as clicked is pasted on the empty scene at each true place: unchanged, smeared by
its movement, stretched as measured by width.py, or both. What is left between both and
the real film is light: glow, shadow and shine. One more copy of the real pictures shows
that making a film of them changes nothing. All free clips.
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
LUMA = np.array([0.3, 0.59, 0.11], np.float32)
yy, xx = np.mgrid[-44:45, -44:45].astype(np.float32)
rng = np.random.default_rng(1)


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


def like(made, real):
    near = np.hypot(xx, yy) <= 19
    a, best = (made @ LUMA)[near], -1.0
    a = a - a.mean()
    for dx in range(-3, 4):
        for dy in range(-3, 4):
            b = np.roll(real @ LUMA, (-dy, -dx), (0, 1))[near]
            b = b - b.mean()
            best = max(best, float((a * b).sum() / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-6)))
    return best


for name, click in CLICK.items():
    path = next(clips.glob(f"{name}.m*"))
    w, h, about = size(path)
    known = {n: p for n, p in tools["places"](name, notes).items() if n >= click}
    last = max(known)
    clear = [n for n in np.linspace(0, int(about["nb_frames"]) - 1, 25).astype(int) if n < click - 12 or n > last + 12]
    seen, bare = pictures(path, range(click, last + 4)), np.stack(list(pictures(path, clear).values()))
    grain = float(np.median(np.std(bare[:, ::16, ::16].astype(np.float32), 0)))
    bare = np.median(bare, 0).astype(np.float32)
    kind = "slr" if "slr" in name else "phone"
    u = (1.0, 0.0) if kind == "slr" else (0.0, 1.0)
    shape = lambda n: tuple(float(np.interp(known[n][0 if kind == "slr" else 1], SHAPE[kind][0], SHAPE[kind][k])) for k in (1, 2))
    piece = lambda picture, n: np.stack([at(picture[:, :, k], known[n][0] + xx, known[n][1] + yy) for k in range(3)], -1)
    ball = piece(seen[click].astype(np.float32), click)
    order = sorted(known)
    speed = {n: abs(np.subtract(known[order[min(i + 1, len(order) - 1)]], known[order[max(i - 1, 0)]])).max() / (min(i + 1, len(order) - 1) - max(i - 1, 0))
             for i, n in enumerate(order)}
    inside = [n for n in order[1:] if 46 < known[n][0] < w - 46 and 46 < known[n][1] < h - 46]
    real = {n: piece(seen[n].astype(np.float32), n) for n in inside}
    behind = {n: piece(bare, n) for n in order}
    shares = np.arange(0, 0.081, 0.005)
    fits = [np.median([like(paste(behind[n], ball, (shape(n), shape(click)), u, e * speed[n]), real[n]) for n in inside]) for e in shares]
    share = float(shares[int(np.argmax(fits))])
    print(f"LAB FILM {name} smeared by {share:.3f} of the step between pictures, grain {grain:.1f}, likeness {max(fits):.2f} against {fits[0]:.2f} unsmeared")
    for n in inside:
        made = paste(behind[n], ball, (shape(n), shape(click)), u, share * speed[n])
        disc = np.hypot(xx, yy) <= 14
        ring = (np.hypot(xx, yy) > 27) & (np.hypot(xx, yy) < 40)
        r, m, b = (p[disc].mean(0) for p in (real[n], made, behind[n]))
        glow = (real[n] - behind[n])[ring].mean(0)
        rough = lambda p: float((p @ LUMA)[disc].std())
        print(f"LAB LIGHT {name} {n} place {known[n][0 if kind == 'slr' else 1]:.0f} smear {share * speed[n]:.1f} px, long {shape(n)[0] / shape(n)[1]:.2f}, "
              f"ball {r.round().astype(int).tolist()} made {m.round().astype(int).tolist()} behind {b.round().astype(int).tolist()} "
              f"glow round it {glow.round().astype(int).tolist()} contrast in it {rough(real[n]):.0f} made {rough(made):.0f}")
    for variant in ("copy", "still", "smeared", "stretched", "both"):
        (out / variant).mkdir(exist_ok=True)
        rate = about["r_frame_rate"]
        film = subprocess.Popen(["ffmpeg", "-v", "error", "-nostdin", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", rate, "-i", "-",
                                 "-c:v", "libx264", "-preset", "ultrafast", "-crf", "4", "-pix_fmt", "yuv420p", str(out / variant / path.name)], stdin=subprocess.PIPE)
        for n in range(last + 4):
            picture = bare
            if n in seen and variant == "copy":
                film.stdin.write(seen[n].tobytes())
                continue
            if n in known:
                now = shape(n) if variant in ("stretched", "both") else shape(click)
                smear = share * speed[n] if variant in ("smeared", "both") and n != click else 0.0
                x, y = (int(round(v)) for v in known[n])
                x0, x1, y0, y1 = max(0, x - 44), min(w, x + 45), max(0, y - 44), min(h, y + 45)
                scene = np.stack([at(bare[:, :, k], x + xx, y + yy) for k in range(3)], -1)
                put = paste(scene, ball, (now, shape(click)), u, smear)
                picture = bare.copy()
                picture[y0:y1, x0:x1] = put[y0 - y + 44:y1 - y + 44, x0 - x + 44:x1 - x + 44]
            # Only the pictures searched need grain, and only round the path.
            if n >= click:
                picture = picture + rng.normal(0, grain, picture.shape).astype(np.float32)
            film.stdin.write(np.clip(np.round(picture), 0, 255).astype(np.uint8).tobytes())
        film.stdin.close()
        assert film.wait() == 0
