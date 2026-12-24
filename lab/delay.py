"""How long after the drawing is done does the screen show it?

delay.py FOLDER NAME COMMAND...

The program must have been built with delay.patch, so that it prints when it was
told that a frame had been drawn.
"""

import re
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

folder, name, *command = sys.argv[1:]
sys.argv = ["clicks.py", folder, name, "none", *command]
import desk  # noqa: E402

source = (Path(__file__).parent / "clicks.py").read_text().split("project = folder")[0]
exec(source)  # The same way to find the picture and to read its number.

project = folder / f"{name}-delay.motion"
shutil.copy(folder / "clean.motion", project)
log_path = folder / f"{name}-delay.log"
log = open(log_path, "wb")
program = desk.start([*command, str(project)], log)
shown = {}
gaps = []
try:
    desk.wait("the picture", find_picture)
    desk.fill()
    time.sleep(3)
    place = find_picture()
    desk.move(*on_screen(place, (300, 200)))
    presents = folder / f"{name}-presents.log"
    watcher = None
    if desk.WINDOWS:
        left, top, scale = place
        at = [left + scale * (clip.EDGE + CELL / 2), top + scale * (clip.EDGE + clip.STRIP / 2)]
        watcher = subprocess.Popen(
            ["built/present.exe", *map(str, at), str(scale * CELL), str(clip.BITS)],
            stdout=open(presents, "wb"),
            stderr=subprocess.STDOUT,
        )
        time.sleep(3)
    last = number(place)
    for step in range(150):
        desk.key("Right")
        end = time.time() + 5
        look = time.time()
        while time.time() < end:
            now = number(place)
            seen = time.time()
            if now != last:
                shown[now] = (look, seen)
                last = now
                break
            look = seen
        time.sleep(0.15)
finally:
    if watcher:
        print("present", "still running" if watcher.poll() is None else presents.read_text()[-500:])
        watcher.kill()
    program.kill()
    program.wait()
    log.close()

drawn = {int(f): float(t) for f, t in re.findall(r"drawn (\d+) ([\d.]+)", log_path.read_text())}
both = sorted(set(drawn) & set(shown))
late = sorted((shown[f][1] - drawn[f]) * 1000 for f in both)
early = sorted((shown[f][0] - drawn[f]) * 1000 for f in both)
if watcher:
    told = {int(f): float(t) for f, t in re.findall(r"shown (\d+) ([\d.]+)", presents.read_text())}
    gaps = sorted((told[f] - drawn[f]) * 1000 for f in set(told) & set(drawn))
    if gaps:
        print(
            f"RESULT {name}: {len(gaps)} pictures; Windows put them on the screen {statistics.median(gaps):.1f} ms "
            f"after the drawing was known to be done; 19 in 20 within {gaps[len(gaps) * 19 // 20]:.1f} ms, "
            f"at most {gaps[-1]:.1f} ms, at least {gaps[0]:.1f} ms"
        )
if not late:
    sys.exit("nothing measured")
print(
    f"RESULT {name}: {len(both)} pictures; seen {statistics.median(late):.1f} ms after the drawing was "
    f"done, at most {late[-1]:.1f} ms, at least {early[0]:.1f} ms; "
    f"looked every {1000 * statistics.median(b - a for a, b in shown.values()):.1f} ms"
)
