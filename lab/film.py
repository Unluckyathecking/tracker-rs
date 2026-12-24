"""Pictures from a clip as arrays."""
import subprocess

import numpy as np


def size(path):
    out = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                          "stream=width,height,avg_frame_rate,r_frame_rate,nb_frames,duration:stream_side_data=rotation", "-of",
                          "default=nw=1", str(path)], check=True, capture_output=True, text=True, timeout=60).stdout
    d = dict(line.split("=", 1) for line in out.split() if "=" in line)
    w, h = int(d["width"]), int(d["height"])
    return (h, w, d) if abs(int(float(d.get("rotation", 0)))) == 90 else (w, h, d)


def pictures(path, wanted):
    w, h, _ = size(path)
    wanted = sorted(set(wanted))
    pick = "+".join(f"eq(n\\,{n})" for n in wanted)
    raw = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(path), "-vf", f"select={pick}", "-fps_mode", "passthrough",
                          "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], check=True, capture_output=True, timeout=300).stdout
    shape = np.frombuffer(raw, np.uint8).reshape(-1, h, w, 3)
    return dict(zip(wanted, shape))


def at(picture, x, y):
    h, w = picture.shape[:2]
    x, y = np.clip(x, 0, w - 1.01), np.clip(y, 0, h - 1.01)
    i, j = x.astype(int), y.astype(int)
    a, b = x - i, y - j
    return (picture[j, i] * (1 - a) + picture[j, i + 1] * a) * (1 - b) + (picture[j + 1, i] * (1 - a) + picture[j + 1, i + 1] * a) * b
