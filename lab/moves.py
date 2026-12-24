"""What a moving mouse costs in the real window: moves.py PROGRAM FILE NAME X Y

X and Y are parts of the screen. Reads the processor time of each thread, so that what
the software graphics do can be told from the rest.
"""
import collections
import ctypes
import os
import subprocess
import sys
import time
from pathlib import Path

program, file, name, x, y = sys.argv[1:]
FRAMES = Path("frames.txt")
TICK = os.sysconf("SC_CLK_TCK")
width, height = 1366, 768
x, y = int(float(x) * width), int(float(y) * height)


X = ctypes.CDLL("libX11.so.6")
TEST = ctypes.CDLL("libXtst.so.6")
X.XOpenDisplay.restype = ctypes.c_void_p
X.XFlush.argtypes = [ctypes.c_void_p]
TEST.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p] + [ctypes.c_int] * 3 + [ctypes.c_ulong]
display = X.XOpenDisplay(None)


def move(dx, dy):
    TEST.XTestFakeMotionEvent(display, -1, x + dx, y + dy, 0)
    X.XFlush(display)


def threads():
    used = collections.Counter()
    for task in Path(f"/proc/{running.pid}/task").iterdir():
        words = (task / "stat").read_text()
        named = words[words.index("(") + 1 : words.rindex(")")]
        numbers = words[words.rindex(")") + 2 :].split()
        kind = "main" if int(task.name) == running.pid else named.rstrip("0123456789:-")
        used[kind] += (int(numbers[11]) + int(numbers[12])) / TICK
    return used


def frames(since, until):
    rows = [tuple(map(float, line.split())) for line in FRAMES.read_text().splitlines() if line.count(" ") == 2]
    return [row for row in rows if since <= row[0] < until]


def reading(what, seconds, pause):
    before, since, k = threads(), time.time(), 0
    while time.time() < since + seconds:
        if pause:
            k += 1
            move(k % 40, k % 25)
            time.sleep(pause)
        else:
            time.sleep(0.2)
    until, after = time.time(), threads()
    seen, took = frames(since, until), until - since
    used = ", ".join(f"{kind} {100 * (after[kind] - before[kind]) / took:.0f}" for kind in after if after[kind] - before[kind] > 0.01)
    ours = 1000 * sum(row[1] for row in seen) / max(1, len(seen))
    whole = 1000 * sum(row[2] for row in seen) / max(1, len(seen))
    print(f"{name}, {what}: {k / took:.0f} moves/s, {len(seen) / took:.0f} frames/s, % of a core: {used or 'none'}; "
          f"a frame: window code {ours:.2f} ms, all but the swap {whole:.2f} ms", flush=True)


running = subprocess.Popen([program, file], env={**os.environ, "LAB_FRAMES": str(FRAMES)})
time.sleep(4)
subprocess.run(["wmctrl", "-r", ":ACTIVE:", "-b", "add,maximized_vert,maximized_horz"], check=False)
move(0, 0)
time.sleep(4)
subprocess.run(["import", "-window", "root", f"shots/{name.replace(' ', '-')}.png"], check=False)
counts = []
for k in range(8):
    since = time.time()
    move(3 + k, 2)
    time.sleep(1.2)
    counts.append(len(frames(since, time.time())))
print(f"{name}, frames after a single movement: {counts}", flush=True)
reading("still", 6, 0)
reading("moving", 8, 0.02)
reading("moving slowly", 8, 0.1)
reading("moving fast", 8, 0.008)
running.kill()
