"""Measure the sample throw in the packaged window with mouse and keys, save, reopen.

person.py COMMAND...   keeps pictures in shots/ and files in saved/
"""
import csv
import math
import subprocess
import sys
import time
from pathlib import Path

import hands
from PIL import ImageGrab

SHOTS, SAVED = Path("shots").resolve(), Path("saved").resolve()
# Read off a picture of the window filling a screen of 1366 by 768.
SAMPLE, MENU = (744, 508), (1338, 39)
SAVE_TABLE, PARABOLA = (1236, 213), (889, 677)
# The button of the dialog for opening, on Linux.
DIALOG_OK = (790, 408)
CORNER, SCALE = (283, 122), 1.25
seen = 0


def see(name):
    global seen
    seen += 1
    ImageGrab.grab().save(SHOTS / f"{seen:02}-{name}.png")


def at(x, y):
    """Where a pixel of the clip is on the screen."""
    return round(CORNER[0] + SCALE * x), round(CORNER[1] + SCALE * y)


def start(command):
    program = subprocess.Popen(command)
    time.sleep(8)
    return program


def choose(path):
    """Answer the file dialog with a path."""
    time.sleep(3)
    see("dialog")
    hands.key("a", "main")
    hands.text(str(path))
    time.sleep(1)
    see("dialog-typed")
    hands.key("enter")
    time.sleep(4)


def save_table(path):
    hands.click(*MENU)
    hands.click(*SAVE_TABLE)
    choose(path)


def table(path):
    with open(path, encoding="utf-8-sig", newline="") as file:
        rows = list(csv.DictReader(file))
    return [tuple(float(row[name]) for name in ("t / s", "x / m", "y / m")) for row in rows]


def fall(rows):
    """g from a parabola through the heights, by least squares."""
    middle = sum(t for t, _, _ in rows) / len(rows)
    sums = [sum((t - middle) ** k for t, _, _ in rows) for k in range(5)]
    right = [sum(y * (t - middle) ** k for t, _, y in rows) for k in range(3)]
    grid = [[sums[i + j] for j in range(3)] + [right[i]] for i in range(3)]
    for i in range(3):
        for j in range(3):
            if i != j:
                part = grid[j][i] / grid[i][i]
                grid[j] = [b - part * a for a, b in zip(grid[i], grid[j])]
    return -2 * grid[2][3] / grid[2][2]


def measure(command):
    program = start(command)
    hands.click(*SAMPLE)
    time.sleep(10)
    see("sample")
    hands.drag(at(31, 430), at(31, 170))
    see("length-drawn")
    hands.text("1")
    hands.key("enter")
    time.sleep(1)
    see("length-set")
    # A few pixels off the middle of the ball, as a person would click.
    hands.click(*at(80.3 + 4, 400.6 - 3))
    time.sleep(15)
    see("graph")
    hands.click(*PARABOLA)
    time.sleep(1)
    see("parabola")
    hands.key("s", "main")
    choose(SAVED / "throw.motion")
    see("saved")
    save_table(SAVED / "first.csv")
    see("table-saved")
    hands.key("q", "main")
    print("closed by itself:", program.wait(20))


def reopen(command):
    program = start(command)
    hands.key("o", "main")
    choose(SAVED / "throw.motion")
    if sys.platform == "linux":
        # This dialog completes paths by itself, so the first answer only finds the file.
        see("dialog-found")
        hands.click(*DIALOG_OK)
    time.sleep(8)
    see("reopened")
    save_table(SAVED / "again.csv")
    hands.key("q", "main")
    print("closed by itself:", program.wait(20))


def check():
    first = table(SAVED / "first.csv")
    away = max(math.hypot(x - 1.6 * t, y - 4.905 * (t - t * t)) for t, x, y in first)
    print(f"{len(first)} points, g = {fall(first):.3f} m/s^2, at most {1000 * away:.1f} mm away")
    same = (SAVED / "first.csv").read_bytes() == (SAVED / "again.csv").read_bytes()
    print("the same table after reopening:", same)
    good = len(first) == 60 and abs(fall(first) / 9.81 - 1) < 0.005 and away < 0.01
    sys.exit(not (good and same))


SHOTS.mkdir(exist_ok=True)
SAVED.mkdir(exist_ok=True)
try:
    measure(sys.argv[1:])
    reopen(sys.argv[1:])
finally:
    see("end")
check()
