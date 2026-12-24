"""Centre and area of dataset B's own outlines, frame by frame, where to click, and the circle with that centre and area."""
import math
import subprocess
import sys
from pathlib import Path

import numpy as np

SHRINK = 4
W, H = 1920 // SHRINK, 1080 // SHRINK
clips, out = Path(sys.argv[1]), Path(sys.argv[2])

for clip in sorted(clips.glob("b-*-masks.mp4")):
    name = clip.name.removesuffix("-masks.mp4")
    raw = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(clip), "-vf", f"scale={W}:{H}:flags=area,format=gray",
                          "-fps_mode", "passthrough", "-f", "rawvideo", "-"], check=True, capture_output=True, timeout=300).stdout
    frames = np.frombuffer(raw, np.uint8).reshape(-1, H, W)
    rows, click = ["frame,x,y,area,at_edge"], None
    for i, frame in enumerate(frames):
        share = np.where(frame > 24, frame / 255.0, 0.0)
        area = share.sum()
        if area < 20:
            rows.append(f"{i},,,0,")
            continue
        x = float((share.sum(0) * (np.arange(W) + 0.5)).sum() / area * SHRINK)
        y = float((share.sum(1) * (np.arange(H) + 0.5)).sum() / area * SHRINK)
        edge = bool(share[:3].any() or share[-3:].any() or share[:, :3].any() or share[:, -3:].any())
        rows.append(f"{i},{x:.2f},{y:.2f},{area * SHRINK**2:.0f},{int(edge)}")
        if click is None and not edge:
            click = (i, 5 * round(x / 5), 5 * round(y / 5))
            circle = (round(x, 2), round(y, 2), round(math.sqrt(area / math.pi) * SHRINK, 2))
    (out / f"{name}-outline.csv").write_text("\n".join(rows) + "\n")
    if click:
        (clips / f"{name}-click.txt").write_text(" ".join(map(str, click)))
        (clips / f"{name}-circle.txt").write_text(" ".join(map(str, circle)))
    print(name, len(frames), "outlines, click at", click)
