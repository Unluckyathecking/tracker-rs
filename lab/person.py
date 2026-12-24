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
from PIL import ImageChops, ImageGrab
from sight import Sight

SHOTS, SAVED = Path("shots", Path(sys.argv[0]).stem).resolve(), Path("saved").resolve()
MAC, LINUX = sys.platform == "darwin", sys.platform == "linux"
seen = 0


def screen():
    return ImageGrab.grab().convert("RGB")


def see(name):
    global seen
    seen += 1
    screen().save(SHOTS / f"{seen:02}-{name}.png")


def look():
    picture = screen()
    return Sight(*picture.size, picture.tobytes())


def wait_for(what, find, seconds=60):
    """What `find` finds on the screen, as soon as it is there."""
    end = time.time() + seconds
    while True:
        found = find(look())
        if found:
            print("found", what, "at", tuple(round(part, 1) for part in found), flush=True)
            return found
        if time.time() > end:
            see(f"no-{what}")
            sys.exit(f"The screen never showed the {what}")
        time.sleep(1)


def settle(seconds=120):
    """Wait until the screen stops changing, but for a clock or a cursor."""
    end, before = time.time() + seconds, screen()
    while time.time() < end:
        time.sleep(3)
        now = screen()
        changed = ImageChops.difference(before, now).convert("L").resize((320, 200))
        if sum(value > 8 for value in changed.tobytes()) < 60:
            return
        before = now
    sys.exit("The screen never came to rest")


def start(command):
    program = subprocess.Popen(command)
    left, right, top = wait_for("window", lambda s: s.main_button() and s.header(), 90)
    # A click where nothing is, so that the window has the keyboard.
    hands.click((left + right) // 2, top + 20)
    return program


def leave_nothing_open():
    """A program left open keeps the output open too, and the step would never end."""
    if MAC:
        subprocess.run(["pkill", "-9", "-f", "MacOS/Open Physics Tracker"], check=False)


def choose(path, saves, wait=4):
    """Answer the file dialog as this system's users do."""
    time.sleep(4)
    see("dialog")
    if MAC:
        if saves:
            hands.key("a", "main")
            # This dialog keeps the ending by itself.
            hands.text(path.stem)
        hands.key("g", "main", "shift")
        time.sleep(2)
        hands.text(str(path.parent if saves else path))
        time.sleep(1)
        see("dialog-typed")
        hands.key("enter")
        time.sleep(3)
        see("dialog-found")
        hands.key("enter")
    else:
        hands.key("a", "main")
        hands.text(str(path))
        time.sleep(1)
        see("dialog-typed")
        hands.key("enter")
        if LINUX and not saves:
            # This dialog completes paths by itself, so the first answer only finds it.
            time.sleep(3)
            hands.click(790, 408)
    time.sleep(wait)


def save_table(path):
    _, right, top = look().header()
    hands.click(right - 28, top + 20)
    see("menu")
    hands.click(right - 130, top + 194)
    choose(path, True)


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


def parabola():
    """The button under the graph. Its place is known from the bottom of the window."""
    left, right, top = look().header()
    height = look().height
    edge = height if LINUX else height - 63 if MAC else height - 48
    bottom = min(top + 720, edge)
    hands.click((left + right) // 2 + 206, bottom - 91)
    time.sleep(2)
    see("parabola")


def open_sample():
    """Where the rule is in the sample."""
    see("welcome")
    _, right, middle = wait_for("button", Sight.main_button)
    hands.click(right + 106, middle)
    rule = wait_for("rule", lambda s: s.header() and s.rule())
    settle()
    see("sample")
    return rule


def follow_ball():
    # A few pixels off its middle, as a person would click.
    x, y = wait_for("ball", Sight.ball)
    place = round(x) + 5, round(y) - 4
    # The circle comes under a pointer that rests, and one click then says yes to it.
    hands.move(*place)
    time.sleep(3)
    see("circle")
    hands.click(*place)
    settle()
    see("graph")


def measure(command):
    program = start(command)
    x, low, high = open_sample()
    hands.drag((round(x), round(low)), (round(x), round(high)))
    see("length-drawn")
    hands.text("1")
    hands.key("enter")
    settle()
    see("length-set")
    follow_ball()
    parabola()
    hands.key("s", "main")
    choose(SAVED / "throw.motion", True)
    see("saved")
    save_table(SAVED / "first.csv")
    see("table-saved")
    hands.key("q", "main")
    print("closed by itself:", program.wait(20))


def reopen(command):
    program = start(command)
    hands.key("o", "main")
    choose(SAVED / "throw.motion", False)
    wait_for("rule", lambda s: s.header() and s.rule())
    settle()
    see("reopened")
    save_table(SAVED / "again.csv")
    see("table-saved-again")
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


def main():
    SHOTS.mkdir(parents=True, exist_ok=True)
    SAVED.mkdir(exist_ok=True)
    try:
        measure(sys.argv[1:])
        reopen(sys.argv[1:])
    finally:
        see("end")
    check()


if __name__ == "__main__":
    main()
