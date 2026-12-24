"""Waits for a program's main window, closes what is in front of it and makes it fill the screen.

A dialog is closed only with its own button. One that asks to accept something or to go
online is left alone, and stops the run.
"""
import re
import time

import screen
from report import Stop, show, step

MENUS = {"file", "edit", "video", "track", "coordinates", "window", "help"}
TOGETHER = 4  # menu words in one row, before any menu is used
STILL = 5  # seconds that a window must stay before it is taken for a dialog
BUTTONS = {"close", "ok", "skip", "cancel"}
ASKS = re.compile(r"accept|agree|licen[cs]e|terms|consent|privacy|permission|allow|register|online|internet|web|connect|download|updat|upgrad|newer")


def menus(words):
    """Whether enough menu words stand in one row."""
    named = [w for w in words if w[0] in MENUS]
    return any(len({w[0] for w in named if abs(w[2] - first[2]) < 6}) >= TOGETHER for first in named if first[0] == "file")


def close(dialog):
    """Whether it had a button to close it with."""
    inside = [w for line in screen.words() for w in line if dialog.holds(w)]
    if any(ASKS.search(w[0]) for w in inside):
        print("  a dialog asks for something, so it is left alone: no")
        show()
        raise Stop("a dialog that asks for something")
    buttons = [w for w in inside if w[0] in BUTTONS]
    if not buttons:
        return False
    word, x, y = max(buttons, key=lambda w: w[2])
    print(f"  dialog in front, pressing its button {word}: {screen.plain(dialog.title)}")
    screen.click((x, y))
    time.sleep(1)
    return True


def ready(seconds=90):
    end, before, since, filled = time.monotonic() + seconds, None, time.monotonic(), False
    while time.monotonic() < end:
        windows = screen.windows()
        if windows != before:
            before, since = windows, time.monotonic()
        words = [w for line in screen.words() for w in line]
        largest = max(windows, key=lambda w: w.wide * w.high, default=None)
        others = [w for w in windows if w is not largest]
        # Before the main window there may be a dialog by itself.
        if largest and not others and not filled and not any(w[0] == "file" for w in words):
            others = [largest]
        held = time.monotonic() - since >= STILL
        if others and (not held or close(others[-1])):
            pass
        elif largest and not filled and others != [largest]:
            screen.fill(largest)
            filled = True
            time.sleep(1)
        elif filled and menus(words):
            return step("window open, with its menus", True)
        time.sleep(0.3)
    return step("window open, with its menus", False)
