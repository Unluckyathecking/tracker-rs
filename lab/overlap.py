"""Click where the circles of a ball and of the disc behind it overlap.

overlap.py FFMPEG COMMAND...   FFMPEG is the one in the package
"""
import json
import subprocess
import sys
import time

import hands
import person
from crash import count, folder
from person import MAC, SAVED, look, see, settle, wait_for

WIDTH, HEIGHT, FRAMES = 640, 480, 24
BALL, DISC, AT = 18, 110, (320, 240)


def rolled(frame):
    return 260 + 5 * frame, 290


def picture(frame):
    """Grey: a white ball that rolls in front of a lighter disc."""
    x, y = rolled(frame)
    grey = bytearray([100]) * (WIDTH * HEIGHT)
    for (cx, cy), radius, value in ((AT, DISC, 170), ((x, y), BALL, 250)):
        for row in range(cy - radius, cy + radius):
            half = (radius**2 - (row + 0.5 - cy) ** 2) ** 0.5
            first, last = round(cx - half), round(cx + half)
            grey[row * WIDTH + first : row * WIDTH + last] = bytes([value]) * (last - first)
    return bytes(grey) + bytes([128]) * (WIDTH * HEIGHT // 2)


def write(ffmpeg, path):
    size = f"{WIDTH}x{HEIGHT}"
    words = ["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-s", size]
    words += ["-r", "30", "-i", "pipe:0", "-c:v", "ffv1", str(path)]
    subprocess.run([ffmpeg, *words], input=b"".join(map(picture, range(FRAMES))), check=True)


def disc(sight):
    """Middle and radius of the disc on the screen: its widest row of light grey."""
    best = None
    for y in range(sight.height // 6, sight.height, 2):
        run = sight.runs(sight.row(y), is_disc, 60)
        if run and (best is None or run[1] - run[0] > best[1] - best[0]):
            best = run
    if best is None or best[1] - best[0] < 120:
        return None
    x, radius = (best[0] + best[1]) / 2, (best[1] - best[0] + 1) / 2
    rows = sight.runs(sight.column(round(x)), is_disc, 4)
    return x, sum(rows) / 2, radius


def is_disc(c):
    return max(c) - min(c) < 6 and 160 < c[0] < 190


def first_mark():
    (copy,) = [json.loads(p.read_text("utf-8")) for p in folder().glob("*/project.json")]
    return copy["objects"][0]["marks"]["0"]


def stop(program):
    if MAC:
        # What was started is `open`, which waits for the program.
        subprocess.run(["pkill", "-f", "MacOS/Open Physics Tracker"], check=True)
    else:
        program.terminate()
    program.wait(20)


def main(ffmpeg, *command):
    clip = SAVED / "overlap.mkv"
    write(ffmpeg, clip)
    program = subprocess.Popen([*command, str(clip)])
    x, y, radius = wait_for("disc", lambda s: s.header() and disc(s), 90)
    settle()
    _, right, top = look().header()
    hands.click(right - 39, top + 68)
    settle()
    see("skipped")
    x, y, radius = wait_for("disc", disc)
    scale = radius / DISC
    place = [round(a + (b - c) * scale) for a, b, c in zip((x, y), rolled(0), AT)]
    after = []
    for name in ("first", "second", "third"):
        hands.click(*place)
        settle()
        see(f"after-the-{name}-click")
        after.append(count())
        print(f"OVERLAP {after[-1]} points after the {name} click", flush=True)
        if after[-1]:
            break
    stop(program)
    if not after[-1]:
        sys.exit("Three clicks tracked nothing")
    mark = first_mark()
    away = max(abs(mark["pixel"][axis] - wanted) for axis, wanted in zip("xy", rolled(0)))
    print(f"OVERLAP {away:.1f} px from the ball, radius {mark['radius']:.1f} (true {BALL})", flush=True)
    if after != [0, 0, FRAMES] or away > 2:
        sys.exit("The click where both circles are did not only ask")
    print("OVERLAP as it should be")


if __name__ == "__main__":
    person.SHOTS.mkdir(parents=True, exist_ok=True)
    SAVED.mkdir(exist_ok=True)
    try:
        main(*sys.argv[1:])
    finally:
        see("end")
        person.leave_nothing_open()
