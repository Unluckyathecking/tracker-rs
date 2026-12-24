"""Does reading and clicking work on this screen? Tried on a plain player and a plain button.

    rehearse.py FOLDER
"""
import subprocess
import sys
import time
from pathlib import Path

import numpy as np

import clips
import screen


def player(clip, frames):
    shown = subprocess.Popen(["ffplay", "-v", "quiet", "-noborder", "-left", "100", "-top", "80", str(clip)])
    began = time.monotonic()
    seen, times, place = [], [], None
    while time.monotonic() < began + 60 and (not seen or seen[-1] < frames - 1):
        got = screen.code(screen.grab())
        times.append(time.monotonic())
        if got:
            seen.append(got[0])
            place = got[1]
    shown.kill()
    shown.wait()
    looks = 1000 * np.diff(times)
    print(f"looks at the screen: {len(times)}, {np.median(looks):.0f} ms apart, at most {looks.max():.0f} ms")
    print(f"different frames read: {len(set(seen))} of {frames}")
    if place:
        print(f"picture at {place[0]:.1f}, {place[1]:.1f}, scale {place[2]:.3f}")
    return bool(seen) and seen[-1] == frames - 1 and seen == sorted(seen) and np.hypot(place[0] - 100, place[1] - 80) < 2


def button():
    shown = subprocess.Popen(["xmessage", "-center", "-buttons", "Close:3,Search:7", "Point Mass"])
    at = screen.wait(lambda: screen.find("Search"), 20)
    if at:
        screen.click(at)
    try:
        return shown.wait(10) == 7
    except subprocess.TimeoutExpired:
        shown.kill()
        return False


def main():
    right = [player(Path(sys.argv[1]) / "steady.mp4", clips.LENGTHS["steady"]), button()]
    print("frames read in order to the last:", "yes" if right[0] else "no")
    print("button found by its word and clicked:", "yes" if right[1] else "no")
    sys.exit(0 if all(right) else 1)


main()
