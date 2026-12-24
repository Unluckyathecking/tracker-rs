"""Make numbered.mp4, whose picture tells its frame number, and a project for it."""

import json
import math
import os
import subprocess
import sys
from pathlib import Path

# CLIP_SCALE=3 makes it 1920 x 1080.
TIMES = int(os.environ.get("CLIP_SCALE", 1))
WIDTH, HEIGHT, FRAMES, RATE = 640 * TIMES, 360 * TIMES, 500, 25
EDGE, STRIP, BITS = 8 * TIMES, 48 * TIMES, 9


def picture(frame):
    """A green edge, then a strip with the frame number in black and white, then grey."""
    green, grey = bytes((0, 200, 0)), bytes((110, 110, 110))
    cell = (WIDTH - 2 * EDGE) // BITS
    row = b"".join(
        (b"\xff" if frame >> bit & 1 else b"\x00") * 3 * cell for bit in range(BITS)
    )
    strip = green * EDGE + row + green * (WIDTH - EDGE - cell * BITS)
    plain = green * EDGE + grey * (WIDTH - 2 * EDGE) + green * EDGE
    edge = green * WIDTH * EDGE
    return edge + strip * STRIP + plain * (HEIGHT - 2 * EDGE - STRIP) + edge


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    folder.mkdir(exist_ok=True)
    size = f"{WIDTH}x{HEIGHT}"
    command = ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", size]
    command += ["-r", str(RATE), "-i", "-", "-pix_fmt", "yuv420p", "-c:v", "libx264"]
    command += ["-g", "10", "-crf", "12", str(folder / "numbered.mp4")]
    with subprocess.Popen(command, stdin=subprocess.PIPE) as ffmpeg:
        for frame in range(FRAMES):
            ffmpeg.stdin.write(picture(frame))
        ffmpeg.stdin.close()
    if ffmpeg.returncode:
        sys.exit("ffmpeg failed")
    project = {
        "version": 1,
        "clip": {
            "name": "numbered.mp4",
            "width": WIDTH,
            "height": HEIGHT,
            "frames": FRAMES,
            "rate": float(RATE),
        },
        "filmed_at": None,
        "range": None,
        "time_origin": None,
        "calibration": {
            "lens": {
                "centre": {"x": WIDTH / 2, "y": HEIGHT / 2},
                "half_diagonal": math.hypot(WIDTH, HEIGHT) / 2,
                "bulge": 0.0,
            },
            "scale": {
                "Line": {"a": {"x": 100.0, "y": HEIGHT - 20.0}, "b": {"x": 500.0, "y": HEIGHT - 20.0}, "length": 1.0}
            },
            "origin": None,
            "angle": 0.0,
            "unit": "m",
        },
        "window": 7,
        "objects": [],
    }
    (folder / "clean.motion").write_text(json.dumps(project))
