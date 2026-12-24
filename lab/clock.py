"""Clocks and frame times: clock.py <clips>. The dataset says how long each LED takes to fade."""
import json
import subprocess
import sys
from pathlib import Path

import numpy as np

from film import size

clips = Path(sys.argv[1])
print("LAB CLOCK parameters", json.dumps(json.loads((clips / "b-parameters.json").read_text()))[:3500])


def small(path, w=160, h=90):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(path), "-vf", f"scale={w}:{h}:flags=area,format=gray",
                          "-fps_mode", "passthrough", "-f", "rawvideo", "-"], check=True, capture_output=True, timeout=300).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, h, w).astype(np.float32)


for path in sorted(clips.glob("led-*.mp4")):
    about = size(path)[2]
    film = small(path)
    moving = film.std(0)
    lit = film[:, moving > 0.5 * moving.max()].mean(1)
    low, high = np.percentile(lit, 2), lit.max()
    share = (lit - low) / (high - low + 1e-6)
    top = int(lit.argmax())
    rate = eval(about["avg_frame_rate"].replace("/", "*1.0/"), {})
    falls = [next((i for i in range(top, len(share)) if share[i] < s), -1) for s in (0.9, 0.7, 0.5, 0.3, 0.2, 0.1, 0.05)]
    steps = np.flatnonzero(np.abs(np.diff(lit)) > 0.25 * (high - low))
    curve = " ".join(f"{v:.0f}" for v in lit[:: max(1, len(lit) // 40)])
    print(f"LAB CLOCK {path.stem} {len(lit)} frames {rate:.3f}/s peak at {top}; frames at 90 70 50 30 20 10 5 %: {falls}; jumps {steps[:8].tolist()}; {curve}")

for path in sorted(clips.glob("b-pend-*-video.mp4")):
    name = path.name.removesuffix("-video.mp4")
    if name[-5:] not in ("45-01", "45-02", "45-03", "90-01", "90-03", "90-04", "50-03", "50-04", "50-05"):
        continue
    about = size(path)[2]
    film = small(path, 480, 270)
    change = np.abs(np.diff(film, axis=0)).reshape(len(film) - 1, -1)
    change = np.sort(change, 1)[:, -1500:].mean(1)
    usual = np.array([np.median(change[max(0, i - 4):i + 5]) for i in range(len(change))])
    same = np.flatnonzero((change < 0.25 * usual) & (usual > 4))
    print(f"LAB CLOCK {name} {len(film)} frames, {about}; pictures that repeat the one before: {len(same)}: {(same + 1)[:40].tolist()}")
