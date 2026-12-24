"""End the program in three ways that must not lose work, or offer it twice.

crash.py COMMAND...   keeps pictures in shots/crash/ and a file in saved/
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

import hands
import person
from person import LINUX, MAC, SAVED, see, settle, wait_for
from sight import Sight

# A line under the path of the ball, in pixels of the clip.
TAPE = (300, 350), (500, 250)


def folder():
    if MAC:
        data = Path.home() / "Library/Application Support"
    elif LINUX:
        data = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state"))
    else:
        data = Path(os.environ["LOCALAPPDATA"])
    return data / "Open Physics Tracker" / "unsaved"


def points(project):
    return sum(len(one["marks"]) for one in project["objects"])


def count():
    """Points in the kept copies. Without any work there is no copy."""
    time.sleep(3)
    return sum(points(json.loads(p.read_text("utf-8"))) for p in folder().glob("*/project.json"))


def expect(wanted, when):
    """The kept copies, which must hold this many points."""
    time.sleep(3)
    copies = [json.loads(p.read_text("utf-8")) for p in folder().glob("*/project.json")]
    found = [points(copy) for copy in copies]
    print(f"copies {when}: {found}, expected {wanted}", flush=True)
    if found != wanted:
        see("wrong-copies")
        sys.exit("Not the copies that should be there")
    return copies


def kill(program):
    if MAC:
        # What was started is `open`, which waits for the program.
        subprocess.run(["pkill", "-9", "-f", "Contents/MacOS/Open Physics Tracker"], check=True)
    else:
        program.kill()
    print("killed:", program.wait(20), flush=True)


def closer(header):
    """Where the system's own button to close the window is."""
    left, right, top = header
    if MAC:
        return left + 15, top - 16
    return right - (10 if LINUX else 25), top - (10 if LINUX else 13)


def work(command):
    """Follow the ball without setting a length."""
    program = person.start(command)
    header = person.look().header()
    person.open_sample()
    hands.click(header[1] - 39, header[2] + 68)
    settle()
    see("skipped")
    person.follow_ball()
    return program, header


def draw_tape():
    hands.key("t", "main")
    time.sleep(1)
    hands.text("tape")
    see("tools")
    hands.key("enter")
    settle()
    # The picture has moved, as there is a graph beside it now.
    x, low, high = wait_for("rule", Sight.rule)
    scale = (low - high) / 260
    ends = [(round(x + (a - 31) * scale), round(low + (b - 430) * scale)) for a, b in TAPE]
    hands.drag(*ends)
    settle()
    see("tape")


def tape_of(copy):
    (tape,) = copy["tools"]["tape"]["all"]
    away = max(
        abs(tape[end][axis] - wanted)
        for end, place in zip(("from", "to"), TAPE)
        for axis, wanted in zip("xy", place)
    )
    print(f"tape: {tape}, at most {away:.1f} px from where it was drawn", flush=True)
    if away > 3:
        sys.exit("The tape is not where it was drawn")
    return tape


def killed(command):
    """Killed with unsaved work. All of it must come back."""
    program, _ = work(command)
    expect([60], "after following")
    draw_tape()
    (before,) = expect([60], "after drawing a tape")
    tape = tape_of(before)
    kill(program)
    if expect([60], "after the kill") != [before]:
        sys.exit("The kill changed the copy")

    program = subprocess.Popen(command)
    left, right, middle = wait_for("offer", Sight.dialog_button, 90)
    settle()
    see("offer")
    hands.click((left + right) // 2, middle)
    wait_for("rule", lambda s: s.header() and s.rule())
    settle()
    see("recovered")
    (after,) = expect([60], "after recovering")
    if tape_of(after) != tape or after["objects"] != before["objects"]:
        sys.exit("What came back is not what was there")
    return program


def close_without_saving(program):
    """Closed by choice, so nothing may be left."""
    hands.click(*closer(person.look().header()))
    _, right, middle = wait_for("question", Sight.dialog_button)
    see("asks")
    # "Close without saving" is beside "Save".
    hands.click(right + 85, middle)
    print("closed:", program.wait(20), flush=True)
    expect([], "after closing without saving")


def close_while_saving(command):
    """Closed as soon as the file dialog is answered."""
    program, header = work(command)
    expect([60], "after following")
    file = SAVED / "closed.motion"
    hands.key("s", "main")
    person.choose(file, True, wait=0)
    hands.click(*closer(header))
    see("closing")
    try:
        code = program.wait(8)
    except subprocess.TimeoutExpired:
        see("still-open")
        if person.look().dialog_button():
            sys.exit("It still asks about work that has been saved")
        # The click came before the dialog was gone.
        print("The first click to close did nothing, so once more", flush=True)
        hands.click(*closer(header))
        code = program.wait(20)
    else:
        print("The first click closed it", flush=True)
    print("closed:", code, flush=True)
    saved = points(json.loads(file.read_text("utf-8")))
    print(f"the file holds {saved} points", flush=True)
    if saved != 60:
        sys.exit("The file does not hold the work")
    expect([], "after closing while saving")


def nothing_offered(command, name):
    # The first screen has its colours only if no dialog darkens it.
    program = person.start(command)
    settle()
    see(name)
    hands.click(*closer(person.look().header()))
    print("closed:", program.wait(20), flush=True)


def main(command):
    expect([], "before")
    close_without_saving(killed(command))
    nothing_offered(command, "nothing-after-discarding")
    close_while_saving(command)
    nothing_offered(command, "nothing-after-saving")
    print("all as it should be")


if __name__ == "__main__":
    person.SHOTS.mkdir(parents=True, exist_ok=True)
    SAVED.mkdir(exist_ok=True)
    try:
        main(sys.argv[1:])
    finally:
        see("end")
