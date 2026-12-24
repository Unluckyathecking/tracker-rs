"""Follows a ball in a program's own window with clicks and keys alone, as a person would.

The words on the menus and buttons are those in the program's public help. Each step
says only whether it could be done.
"""
import os
import re
import signal
import subprocess
import time

import numpy as np

import screen
import start
from report import Stop, step

# Without a new frame for this long, a search has stopped.
QUIET = 5


def menu(*names):
    at = None
    for name in names:
        at = step(f"menu {name}", screen.wait(lambda: screen.find(name, at), 20))
        screen.click(at)
        time.sleep(0.5)


class Program:
    """A new process for each clip, ended with everything it started."""

    def __init__(self, command):
        self.command = command

    def __enter__(self):
        self.process = subprocess.Popen(self.command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        try:
            start.ready()
        except Stop:
            self.__exit__(Stop)
            raise
        return self

    def __exit__(self, why=None, *_):
        if why is Stop:
            ended = self.process.poll()
            print(f"  what was started is {'still running' if ended is None else f'over, with {ended}'}")
        try:
            os.killpg(self.process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        self.process.wait()

    def version(self, wanted):
        exact = re.compile(rf"(?<![\d.]){re.escape(wanted)}(?!\.?\d)")
        shown = lambda: any(exact.search(text) for text in [w.title for w in screen.windows()] + [p[0] for line in screen.words() for p in line]) or None
        if not shown():
            menu("Help", "About Tracker")
        # Such a box can name people, so a failure here shows few of its words.
        step(f"says it is {wanted}", screen.wait(shown, 20), names=True)

    def open(self, clip):
        """Seconds from confirming the file to its first frame on the screen."""
        menu("File", "Open File")
        time.sleep(2)
        screen.write(str(clip))
        began = time.monotonic()
        first = lambda: True if (got := screen.code(screen.grab())) and got[0] == 0 else None
        step("first frame shown", screen.wait(first, 120))
        return time.monotonic() - began

    def follow(self, x, y, fast):
        """The last frame reached, and the seconds from starting the search to reaching it."""
        menu("Track", "New", "Point Mass")
        _, (left, top, scale) = step("frame can be read", screen.wait(lambda: screen.code(screen.grab()), 10))
        screen.click((left + scale * x, top + scale * y), "ctrl", "shift")
        search = step("button Search", screen.wait(lambda: screen.find("Search"), 20))
        if fast:
            screen.click(step("box Fast", screen.wait(lambda: screen.find("Fast"), 20)))
        screen.click(search)
        began = changed = time.monotonic()
        last = 0
        while (now := time.monotonic()) < changed + QUIET:
            got = screen.code(screen.grab())
            if got and got[0] != last:
                last, changed = got[0], now
        step("frames went by", last > 0)
        return last, changed - began

    def export(self, file):
        """The table the program writes: a row for each place, with the time, x and y."""
        menu("File", "Export", "Data File")
        for word in ("Full Precision", "Save As"):
            screen.click(step(f"button {word}", screen.wait(lambda: screen.find(word), 20)))
        time.sleep(2)
        screen.write(str(file))
        step("table written", screen.wait(lambda: file.exists() or None, 30))
        time.sleep(1)
        return table(file.read_text(errors="replace"))


def table(text):
    rows = []
    for line in text.splitlines():
        try:
            rows.append([float(part) for part in line.replace(",", "\t").split("\t") if part.strip()][:3])
        except ValueError:
            continue  # A heading.
    return np.array([row for row in rows if len(row) == 3])
