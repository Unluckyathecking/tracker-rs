"""How busy the packaged window keeps the processor while nobody touches it (macOS, Linux).

idle.py COMMAND...   keeps pictures in shots/idle/
"""
import os
import subprocess
import sys
import time

import hands
import person
from crash import count
from person import MAC, SAVED, see, settle, start, wait_for
from sight import Sight

SECONDS = 8
# A package from before the program asked about circles.
BEFORE = "BEFORE" in os.environ
pid = None


def used():
    """Seconds of processor time that the program has used so far."""
    line = subprocess.run(["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True, check=True)
    total = 0.0
    for part in line.stdout.strip().replace("-", ":").split(":"):
        total = 60 * total + float(part)
    return total


def measure(what, meanwhile=lambda: time.sleep(SECONDS)):
    """Three readings, as a share of one core."""
    time.sleep(2)
    see(what.replace(" ", "-"))
    shares = []
    for _ in range(3):
        before, since = used(), time.time()
        meanwhile()
        shares.append(100 * (used() - before) / (time.time() - since))
    print(f"IDLE {what}: " + ", ".join(f"{share:.1f}" for share in shares) + " % of one core", flush=True)


def move_about(x, y):
    """Something to do, to show that the reading sees it."""
    end = time.time() + SECONDS
    k = 0
    while time.time() < end:
        k += 1
        hands.move(x + k % 40, y + k % 25)
        time.sleep(0.02)


def quick_click(x, y):
    """Before a circle can have come under the pointer, so that the program asks."""
    hands.move(x, y)
    time.sleep(0.02)
    hands.button(True)
    time.sleep(0.05)
    hands.button(False)
    time.sleep(1)


def ask_first():
    x, y = wait_for("ball", Sight.ball)
    place = round(x) + 5, round(y) - 4
    quick_click(*place)
    settle()
    if count():
        sys.exit("It tracked without a question")
    measure("a question open")
    hands.click(*place)
    settle()


def curve_button(sight):
    """The button for a parabola: a white piece as high as a button, left of its word."""
    left, right, _ = sight.header()
    x = (left + right) // 2 + 172
    first, found = None, None
    # The graph above it is white as well, so the lowest piece is the one.
    for y in range(sight.height // 2, sight.height):
        if min(sight.at(x, y)) > 250:
            first = y if first is None else first
        elif first is not None:
            if 18 <= y - first <= 34:
                found = x, (first + y) // 2
            first = None
    return found


def main(command):
    global pid
    program = start(command)
    # On a Mac, what was started is `open`, which waits for the program.
    find = ["pgrep", "-f", "MacOS/Open Physics Tracker"]
    pid = int(subprocess.run(find, capture_output=True, check=True).stdout) if MAC else program.pid
    measure("first screen")
    x, low, high = person.open_sample()
    measure("before the length is drawn")
    hands.drag((round(x), round(low)), (round(x), round(high)))
    measure("typing the length")
    hands.text("1")
    measure("a length typed")
    # A click where nothing is takes the cursor out of the box.
    left, right, top = person.look().header()
    hands.click((left + right) // 2, top + 20)
    measure("a length typed and no cursor")
    hands.click(left + 257, top + 66)
    hands.key("a", "main")
    hands.text("1")
    hands.key("enter")
    settle()
    measure("before a click on the ball")
    if BEFORE:
        person.follow_ball()
    else:
        ask_first()
    if count() != 60:
        see("not-tracked")
        sys.exit(f"{count()} points after the answer")
    measure("a graph on show")
    hands.click(*wait_for("curve", curve_button))
    settle()
    measure("a graph with a curve")
    left, right, top = person.look().header()
    measure("the mouse moving", lambda: move_about((left + right) // 2, top + 200))
    hands.key("s", "main")
    person.choose(SAVED / "idle.motion", True)
    hands.key("q", "main")
    print("closed by itself:", program.wait(20))


if __name__ == "__main__":
    if BEFORE:
        person.SHOTS = person.SHOTS.with_name("idle-before")
    person.SHOTS.mkdir(parents=True, exist_ok=True)
    SAVED.mkdir(exist_ok=True)
    try:
        main(sys.argv[1:])
    finally:
        see("end")
        person.leave_nothing_open()
