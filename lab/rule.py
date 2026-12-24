"""Pixels for each mm along the rule, read from the picture itself: rule.py <clips> <notes> <out>."""
import sys
from pathlib import Path

import numpy as np

from film import pictures, size

clips = Path(sys.argv[1])
WINDOW = 260


def strength(signal, period):
    t = np.arange(signal.shape[-1])
    return np.abs((signal * np.exp(-2j * np.pi * t / period)).sum(-1))


for name, along, lines in (("a-slr-02", 1, (440, 660)), ("a-slr-10", 1, (440, 660)), ("a-phone-02", 0, (380, 620)), ("a-phone-10", 0, (380, 620))):
    path = next(clips.glob(f"{name}.m*"))
    w, h, about = size(path)
    many = int(about["nb_frames"])
    seen = pictures(path, np.linspace(2, many - 3, 15).astype(int))
    still = np.median(np.stack([p[:, :, 1] for p in seen.values()]), 0)
    if along == 0:
        still = still.T
    # The rule and nothing else, to count its marks by eye.
    crop = still[lines[0]:lines[1]].astype(np.uint8)
    (Path(sys.argv[3]) / f"rule-{name}.pgm").write_bytes(b"P5 %d %d 255\n" % crop.shape[::-1] + crop.tobytes())
    band = still[lines[0]:lines[1]]
    band = (band[:-1] + band[1:]) / 2
    soft = np.stack([np.convolve(line, np.ones(31) / 31, "same") for line in band])
    band = band - soft
    periods = np.arange(17.0, 25.0, 0.05)
    starts = range(0, band.shape[1] - WINDOW, WINDOW // 2)
    taper = np.hanning(WINDOW)
    # Each window: the lines whose 10 mm pattern stands out most from other periods.
    told = []
    for s in starts:
        piece = band[:, s:s + WINDOW] * taper
        power = np.stack([strength(piece, p) for p in periods], 1)
        clear = power.max(1) / (np.median(power, 1) + 1e-6)
        best = np.argsort(clear * power.max(1))[-12:]
        each = periods[power[best].argmax(1)]
        middle = np.median(each)
        told.append(f"{s + WINDOW // 2}:{middle / 10:.3f}~{np.median(np.abs(each - middle)) / 10:.3f}")
    print(f"LAB RULE {name} {w}x{h} place:px per mm~spread of 12 lines", " ".join(told))
