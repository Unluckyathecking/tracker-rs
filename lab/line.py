"""Put down the middle of a circle, then go back and draw the length line with two clicks.

line.py COMMAND...   the line must begin at the first of those two clicks
"""
import json
import sys
import time

import hands
import person
from crash import count, folder
from overlap import stop
from person import SAVED, look, see, settle, start, wait_for
from sight import Sight

# The ends of the rule and a place on the bare wall, in pixels of the clip.
BOTTOM, TOP, WALL = (31, 430), (31, 170), (320, 250)


def on_screen(place):
    """Looked up each time, as the words above the picture can move it."""
    x, low, high = wait_for("rule", Sight.rule)
    scale = (low - high) / (BOTTOM[1] - TOP[1])
    return round(x + (place[0] - 31) * scale), round(low + (place[1] - 430) * scale)


def line():
    time.sleep(3)
    copies = [json.loads(p.read_text("utf-8")) for p in folder().glob("*/project.json")]
    scales = [copy["calibration"]["scale"] for copy in copies]
    if len(scales) != 1 or not scales[0]:
        sys.exit(f"LINE no length was set: {scales}")
    return scales[0]["Line"]


def main(command):
    program = start(command)
    person.open_sample()
    left, right, top = look().header()
    hands.click(right - 39, top + 68)
    settle()
    hands.click(*on_screen(WALL))
    settle()
    see("no-clear-edge")
    hands.click(*on_screen(WALL))
    settle()
    see("middle-of-a-circle")
    if count():
        sys.exit("LINE it tracked something on the bare wall")

    hands.click(left + 316, top + 20)
    settle()
    see("back-at-the-length")
    hands.click(*on_screen(BOTTOM))
    see("first-end")
    # Off the rule, so that nothing hides it when it is looked for again.
    hands.move(*on_screen(WALL))
    time.sleep(1)
    see("on-the-way")
    hands.click(*on_screen(TOP))
    settle()
    see("second-end")
    hands.text("1")
    hands.key("enter")
    settle()
    see("length-set")
    found = line()
    stop(program)
    away = [
        max(abs(found[end][axis] - wanted) for axis, wanted in zip("xy", place))
        for end, place in (("a", BOTTOM), ("b", TOP))
    ]
    print(f"LINE {found}", flush=True)
    print(f"LINE begins {away[0]:.1f} px from the first click, ends {away[1]:.1f} px from the second")
    if max(away) > 3:
        sys.exit("LINE is not where the two clicks were")
    print("LINE as it should be")


if __name__ == "__main__":
    person.SHOTS.mkdir(parents=True, exist_ok=True)
    SAVED.mkdir(exist_ok=True)
    try:
        main(sys.argv[1:])
    finally:
        see("end")
        person.leave_nothing_open()
