"""Where clip E changes shot or repeats a frame, and a strip to choose a click from."""
import subprocess
import sys
from pathlib import Path

clip, out = Path(sys.argv[1]) / "e.webm", Path(sys.argv[2])


def ffmpeg(*args):
    return subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(clip), *args], check=True, capture_output=True, text=True, timeout=600).stdout


ffmpeg("-vf", "fps=1/2,scale=240:-2,tile=8x9", "-frames:v", "1", str(out / "e-strip.png"))
text = ffmpeg("-vf", "scale=480:-2,format=gray,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-", "-f", "null", "-")
times = [line.split("pts_time:")[1].strip() for line in text.splitlines() if "pts_time:" in line]
changes = [line.split("=")[1] for line in text.splitlines() if line.startswith("lavfi")]
(out / "e-changes.csv").write_text("time,change\n" + "\n".join(f"{t},{c}" for t, c in zip(times, changes)) + "\n")
