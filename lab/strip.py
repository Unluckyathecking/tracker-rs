"""The strip with the two rules, from the middle value of 15 pictures: strip.py <clips> <out>."""
import sys
from pathlib import Path

import numpy as np

from film import pictures, size

clips, out = map(Path, sys.argv[1:3])
for name in [f"a-slr-{n:02}" for n in (2, 3, 4, 7, 9, 10)] + [f"a-phone-{n:02}" for n in (2, 3, 5, 7, 9, 10)]:
    path = next(clips.glob(f"{name}.m*"))
    seen = pictures(path, np.linspace(2, int(size(path)[2]["nb_frames"]) - 3, 15).astype(int))
    still = np.median(np.stack([p[:, :, 1] for p in seen.values()]), 0)
    low, high, still = (440, 660, still) if "slr" in name else (380, 620, still.T)
    crop = still[low:high].astype(np.uint8)
    (out / f"strip-{name}.pgm").write_bytes(b"P5 %d %d 255\n" % crop.shape[::-1] + crop.tobytes())
    print("LAB STRIP", name, "across from", low, "to", high)
