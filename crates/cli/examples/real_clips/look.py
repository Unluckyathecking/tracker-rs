"""Small crops and frame times, to choose where to click. Not part of any result."""
import json
import subprocess
import sys
from pathlib import Path

clips, out = Path(sys.argv[1]), Path(sys.argv[2])
out.mkdir()


def run(*args):
    return subprocess.run(args, check=True, capture_output=True, text=True, timeout=300).stdout


def picture(clip, frame, name, filters):
    pick = f"select=eq(n\\,{frame}),{filters}"
    run("ffmpeg", "-v", "error", "-nostdin", "-i", str(clip), "-vf", pick, "-frames:v", "1", "-fps_mode", "passthrough", str(out / name))


def describe(clip):
    text = run("ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
               "stream=codec_name,width,height,pix_fmt,avg_frame_rate,r_frame_rate,nb_frames,time_base:stream_side_data=rotation:packet=pts_time,duration_time",
               "-of", "json", str(clip))
    data = json.loads(text)
    times = sorted(float(p["pts_time"]) for p in data["packets"] if "pts_time" in p)
    gaps = {}
    for a, b in zip(times, times[1:]):
        gap = f"{1000 * (b - a):.2f}"
        gaps[gap] = gaps.get(gap, 0) + 1
    print(clip.name, len(times), "frames", {k: v for k, v in data["streams"][0].items()}, "gaps in ms", dict(sorted(gaps.items(), key=lambda g: -g[1])[:6]))


for clip in sorted(clips.iterdir()):
    describe(clip)

for name, frame, x, y in (("a-slr-01.mov", 204, 1760, 380), ("a-slr-01.mov", 208, 1087, 380), ("a-slr-01.mov", 211, 190, 380),
                          ("a-slr-02.mov", 235, 1760, 380), ("a-phone-01.mp4", 16, 10, 540), ("a-phone-01.mp4", 20, 660, 540),
                          ("a-phone-01.mp4", 24, 1600, 540)):
    picture(clips / name, frame, f"{Path(name).stem}-{frame}.png", f"crop=320:240:{min(x, 1600)}:{y}")
for size in (45, 90, 150):
    for frame in (0, 20):
        picture(clips / f"b-pend-{size}-01-video.mp4", frame, f"b-pend-{size}-{frame}.png", "scale=640:-2")
        picture(clips / f"b-pend-{size}-01-masks.mp4", frame, f"b-pend-{size}-{frame}-mask.png", "scale=320:-2")
for size in ("low", "high"):
    for frame in (0, 20):
        picture(clips / f"b-slid-{size}-01-video.mp4", frame, f"b-slid-{size}-{frame}.png", "scale=640:-2")
for frame in (0, 8, 500):
    picture(clips / "d.mp4", frame, f"d-{frame}.png", "scale=464:-2")
for second in range(0, 132, 11):
    picture(clips / "e.webm", second * 25, f"e-{second:03}.png", "scale=480:-2")
