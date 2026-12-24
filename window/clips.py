"""Short made-up clips of a ball on a known path, with each frame's number in the picture.

    clips.py FOLDER

A strip near the top holds a magenta square, nine bits, a parity bit and a green square,
so that the frame on show, and where the picture is, can be read off a screen.
"""
import subprocess
import sys
from pathlib import Path

import numpy as np

WIDTH, HEIGHT, RATE, RADIUS = 640, 480, 30, 14
# The strip: its corner, the side of a cell, and how many bits lie between the squares.
LEFT, TOP, CELL, BITS = 64, 16, 32, 10
STILL, STEADY = 60, 120


def path(name, frame):
    """The middle of the ball in pixels, with 0 at the picture's top left corner."""
    if name == "still-1":
        return 200.5, 180.5
    if name == "still-2":
        return 450.5, 360.5
    return 120.5 + 3.25 * frame, 110.5 + 2.5 * frame


LENGTHS = {"still-1": STILL, "still-2": STILL, "steady": STEADY}


def cells(frame):
    bits = [frame >> k & 1 for k in range(BITS - 1)]
    return [(255, 0, 255)] + [(255 * b,) * 3 for b in bits + [sum(bits) % 2]] + [(0, 255, 0)]


def picture(name, frame):
    y, x = np.mgrid[:HEIGHT, :WIDTH] + 0.5
    ground = 90 + 6 * np.sin(0.11 * x + 0.05 * y) + 6 * np.sin(0.13 * y - 0.04 * x)
    cx, cy = path(name, frame)
    ball = np.clip(RADIUS + 0.5 - np.hypot(x - cx, y - cy), 0, 1)
    grey = ground + (200 - ground) * ball + np.random.default_rng(frame).normal(0, 2, ground.shape)
    out = np.repeat(np.clip(grey, 0, 255).astype(np.uint8)[..., None], 3, 2)
    for k, colour in enumerate(cells(frame)):
        out[TOP:TOP + CELL, LEFT + k * CELL:LEFT + (k + 1) * CELL] = colour
    return out


def main():
    folder = Path(sys.argv[1])
    for name, frames in LENGTHS.items():
        pictures = b"".join(picture(name, n).tobytes() for n in range(frames))
        subprocess.run(["ffmpeg", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{WIDTH}x{HEIGHT}", "-r", str(RATE),
                        "-i", "-", "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p", str(folder / f"{name}.mp4")],
                       input=pictures, check=True)
        print(f"{name}: {frames} frames")


if __name__ == "__main__":
    main()
