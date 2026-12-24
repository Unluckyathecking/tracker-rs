"""Uses the packaged window on a published clip, as a student would with a mouse and keys.

    trial.py swing|drop|fast|small PROGRAM CLIP FOLDER_FOR_PICTURES

Every picture and word of the window goes to the folder. The public log gets no more than
the steps done.
"""
import csv
import shutil
import subprocess
import sys
import time
from pathlib import Path

import cv2

import eyes
import hands

kind, program, clip, out = sys.argv[1], *map(Path, sys.argv[2:5])
out.mkdir(parents=True, exist_ok=True)
notes = open(out / "notes.txt", "w", buffering=1)
count = {"clicks": 0, "drags": 0, "typed": 0, "keys": 0}
SIZE = {"swing": (1920, 1080), "drop": (1080, 1920), "fast": (1920, 1080), "small": (640, 360)}
# Where these stood in an earlier picture, for when they cannot be read.
KNOWN = {"Choose a video": (585, 508), "Set length": (406, 85)}
BEGAN = time.monotonic()
number = 0
process = None


def note(text):
    print(f"[{time.monotonic() - BEGAN:6.1f}] {text}", file=notes)


def look(name):
    global number
    number += 1
    picture = eyes.grab()
    eyes.Image.fromarray(picture).save(out / f"{number:02}-{name}.png")
    note(f"--- {number:02} {name}\n{eyes.said(picture)}\n---")


def act(name, how, do):
    """Do one thing, and see how soon the window answers."""
    count[how] += 1
    before = eyes.grab()
    began = time.monotonic()
    do()
    spent = time.monotonic() - began
    first, last = eyes.settle(before)
    note(f"ACT {name}: input took {spent:.2f} s, then the screen went on changing for {last:.2f} s")


def click(name, at):
    act(name, "clicks", lambda: hands.click(*map(round, at)))


def press(name, *keys):
    act(name, "keys", lambda: hands.key(*keys))


def write(text):
    act(f"type {text}", "typed", lambda: hands.text(text))


def button(words, seconds=15, dx=0):
    got, at, took = eyes.wait_for(words, seconds=seconds)
    if not got and words in KNOWN:
        note(f"UNREAD {words}, so its usual place")
        got, at = words, KNOWN[words]
    if not got:
        look(f"no-{words.replace(' ', '-')}")
        print(f"  not found: {words}")
        note(f"MISSING {words}")
        return False
    click(words, (at[0] + dx, at[1]))
    return True


def came(name, *phrases, seconds=60):
    got, at, took = eyes.wait_for(*phrases, seconds=seconds)
    note(f"CAME {name}: {got} after {took:.1f} s")
    print(f"  {name}: {'yes' if got else 'NO'}")
    return got


def windows():
    return subprocess.run(["wmctrl", "-lG"], capture_output=True, text=True).stdout


def choose_file(path):
    """Type a path in the system's own dialog."""
    end = time.monotonic() + 20
    while len(windows().splitlines()) < 2 and time.monotonic() < end:
        time.sleep(0.1)
    time.sleep(1.5)
    look("file-dialog")
    note(windows())
    hands.key("a", "main")
    hands.text(str(path))
    time.sleep(0.5)
    count["typed"] += 1
    press("Enter in the dialog", "enter")
    # The dialog for opening only goes to the folder, and wants the file and its button.
    time.sleep(1.5)
    if len(windows().splitlines()) > 1:
        look("file-found")
        button(path.name, 5)
        button("OK", 5)
        time.sleep(1.5)
    if len(windows().splitlines()) > 1:
        look("dialog-still-open")


def start():
    global process
    before = eyes.grab()
    began = time.monotonic()
    process = subprocess.Popen([program], stdout=notes, stderr=notes, start_new_session=True)
    eyes.settle(before, quiet=3)
    note(f"started, looked at after {time.monotonic() - began:.1f} s")
    came("first screen", "Choose a video")
    look("start")
    note(windows())


def close():
    act("close the window", "clicks", lambda: hands.key("F4", "alt"))
    for _ in range(50):
        if process.poll() is not None:
            break
        time.sleep(0.2)
    print(f"  closed: {process.poll()}")
    note(f"CLOSED {process.poll()}")
    if process.poll() is None:
        look("still-open")


def on_screen(*places):
    left, top, scale, has_graph = eyes.picture_place(SIZE[kind])
    note(f"PICTURE at {left:.0f},{top:.0f}, {scale:.4f} of its size, graph open {has_graph}")
    return [(left + x * scale, top + y * scale) for x, y in places]


def open_file(path):
    button("Choose a video")
    choose_file(path)


def length(a, b, words, unit=None):
    ends = on_screen(a, b)
    act("drag along the known length", "drags", lambda: hands.drag(*[tuple(map(round, e)) for e in ends]))
    look("line-drawn")
    write(words)
    if unit:
        click("the unit", (326, 85))
        look("units")
        click(unit, eyes.find(unit) or (326, 156))
    look("length-typed")
    if not button("Set length"):
        press("Enter for the length", "enter")
    look("length-set")


def results(name, model):
    if model == "Parabola":
        button("Parabola")
    else:
        button("More")
        look("more-curves")
        button(model)
    look(f"{name}-curve")
    button("More detail")
    look(f"{name}-detail")


def finish(folder):
    project, table = folder / f"{kind}.motion", folder / f"{kind}.csv"
    press("Ctrl S", "s", "main")
    choose_file(project)
    look("saved")
    close()
    print(f"  project written: {project.exists()}")
    start()
    open_file(project)
    came("graph again", "Best fit")
    time.sleep(3)
    look("reopened")
    button("More detail", 5)
    look("reopened-detail")
    click("the menu", (1338, 39))
    look("menu")
    button("Save table")
    choose_file(table)
    look("table-saved")
    print(f"  table written: {table.exists()}")
    if table.exists():
        note("TABLE\n" + table.read_text())
    close()


def swing():
    length((897, 380), (1113, 380), "7.3 cm")
    click("the ball", on_screen((1005, 380))[0])
    look("tracking")
    began = time.monotonic()
    came("tracking over", "Here is your graph", "Tracking stopped", "Mark the rest by hand", seconds=300)
    note(f"about {time.monotonic() - began:.0f} s of tracking")
    look("tracked")
    results("sine", "Sine wave")
    # Which way the graph opens on is the window's choice, so read the other one too.
    is_up = eyes.find("Up (y)")
    if button("Up (y)" if is_up else "Across (x)"):
        look("ways")
        if button("Across (x)" if is_up else "Up (y)"):
            look("other-way")
            if not eyes.find("Angular frequency"):
                button("More")
                button("Sine wave")
                look("other-way-sine")


def places(shrunk=1):
    rows = csv.reader(open(Path(__file__).with_name("places.csv")))
    name = "drop" if kind == "drop" else "fast"
    return {int(f): (float(x) / shrunk, float(y) / shrunk) for clip_name, f, x, y in rows if clip_name == name}


def fall(known, press_to_start):
    """Click the ball where it first shows, then do what the window asks."""
    first, last = min(known), max(known)
    for keys in press_to_start:
        count["keys"] += 1
        hands.key(*keys)
        time.sleep(0.2)
    time.sleep(1)
    look("at-first-frame")
    frames = int(cv2.VideoCapture(str(clip)).get(cv2.CAP_PROP_FRAME_COUNT))
    note(f"{frames} frames, showing {eyes.frame_shown(frames - 1):.2f}, meant {first}")
    click("the ball", on_screen(known[first])[0])
    answer = came("an answer", "Mark the rest by hand", "Tracking stopped", "Here is your graph", seconds=60)
    look("after-one-click")
    if answer != "Here is your graph":
        go_on(known, first, last, frames)
    results("parabola", "Parabola")


def go_on(known, first, last, frames):
    if eyes.find("Mark by hand"):
        button("Mark by hand")
        look("by-hand")
    marked = {first}
    for _ in range(20):
        shown = eyes.frame_shown(frames - 1)
        note(f"showing frame {shown}")
        frame = None if shown is None else round(shown)
        if frame not in known or frame in marked:
            break
        click(f"the ball in frame {frame}", on_screen(known[frame])[0])
        marked.add(frame)
        if len(marked) < 4 or frame == last:
            look(f"marked-{frame}")
    note(f"marked {sorted(marked)}")
    look("all-marked")
    button("Done", 5) or button("Finish here", 5)
    look("done")


def drop():
    length((497, 151.2), (498, 1667.8), "70", "cm")
    fall(places(), [("Right",)] * 10)


def fast(shrunk=1):
    length((10 / shrunk, 543 / shrunk), (1884.5 / shrunk, 543 / shrunk), "88 cm")
    fall(places(shrunk), [("Right", "shift")] * 12 + [("Right",)] * 9)


def small():
    fast(3)


print(kind)
start()
open_file(clip)
is_open = came("clip open", "Drag along")
look("opened")
if not is_open:
    sys.exit("The clip did not open")
{"swing": swing, "drop": drop, "fast": fast, "small": small}[kind]()
note(f"ACTIONS to the result {count}, without the file dialogs' own clicks")
finish(clip.parent)
note(f"ACTIONS in all {count}")
print(f"  {sum(count.values())} actions in all")
for kept in (clip.parent / f"{kind}.motion", clip.parent / f"{kind}.csv"):
    if kept.exists():
        shutil.copy(kept, out)
