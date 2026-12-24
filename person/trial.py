"""Uses the packaged window on a published clip, as a student would with a mouse and keys.

    trial.py swing|drop PROGRAM CLIP FOLDER_FOR_PICTURES

Every picture and word of the window goes to the folder. The public log gets no more than
the steps done.
"""
import csv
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
number = 0
process = None


def note(text):
    print(text, file=notes)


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


def choose_file(path, is_new=False):
    """Type a path in the system's own dialog."""
    end = time.monotonic() + 20
    while len(windows().splitlines()) < 2 and time.monotonic() < end:
        time.sleep(0.1)
    time.sleep(1.5)
    look("file-dialog")
    note(windows())
    if is_new:
        hands.key("a", "main")
    else:
        hands.key("l", "main")
        time.sleep(0.5)
    hands.text(str(path))
    time.sleep(0.5)
    count["typed"] += 1
    press("Enter in the dialog", "enter")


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


def still(frame):
    file = clip.parent / f"{kind}-{frame}.png"
    if not file.exists():
        video = cv2.VideoCapture(str(clip))
        for _ in range(frame + 1):
            read, picture = video.read()
        assert read
        cv2.imwrite(str(file), picture)
    return file


def on_screen(frame, *places):
    left, top, scale, sure = eyes.picture_place(still(frame))
    note(f"PICTURE at {left},{top}, {scale:.4f} of its size, sure {sure:.3f}")
    return [(left + x * scale, top + y * scale) for x, y in places]


def open_file(path):
    button("Choose a video")
    choose_file(path)


def length(frame, a, b, words):
    ends = on_screen(frame, a, b)
    act("drag along the known length", "drags", lambda: hands.drag(*[tuple(map(round, e)) for e in ends]))
    look("line-drawn")
    write(words)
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
    choose_file(project, True)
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
    size = [w.split() for w in windows().splitlines()][-1]
    click("the menu", (int(size[2]) + int(size[4]) - 28, int(size[3]) + 22))
    look("menu")
    button("Save table")
    choose_file(table, True)
    look("table-saved")
    print(f"  table written: {table.exists()}")
    if table.exists():
        note("TABLE\n" + table.read_text())
    close()


def swing():
    length(0, (897, 380), (1113, 380), "7.3 cm")
    click("the ball", on_screen(0, (1005, 380))[0])
    look("clicked")
    began = time.monotonic()
    came("tracking over", "Here is your graph", "Tracking stopped", "Mark the rest by hand", seconds=300)
    note(f"about {time.monotonic() - began:.0f} s of tracking")
    look("tracked")
    results("sine", "Sine wave")


def shown():
    """The frame on show, from the clock beside the tape."""
    screen = eyes.grab()
    strip = screen[-90:, screen.shape[1] // 2:]
    return " / ".join(" ".join(w[0] for w in line) for line in eyes.read(strip, 4))


def drop():
    places = {int(r[0]): (float(r[1]), float(r[2])) for r in csv.reader(open(Path(__file__).with_name("drop.csv")))}
    first, *rest = places
    length(0, (497, 151.2), (498, 1667.8), "70 cm")
    for _ in range(first):
        count["keys"] += 1
        hands.key("Right")
        time.sleep(0.15)
    time.sleep(1)
    look("at-first-frame")
    click("the ball", on_screen(first, places[first])[0])
    came("an answer", "Mark the rest by hand", "Tracking stopped", "Here is your graph", seconds=60)
    look("after-one-click")
    button("Mark by hand")
    look("by-hand")
    for frame in rest:
        note(f"for frame {frame} the window's clock says: {shown()}")
        click(f"the ball in frame {frame}", on_screen(frame, places[frame])[0])
        if frame in (rest[0], rest[-1]):
            look(f"marked-{frame}")
    button("Done")
    look("done")
    results("parabola", "Parabola")


print(kind)
start()
open_file(clip)
came("clip open", "Drag along")
look("opened")
{"swing": swing, "drop": drop}[kind]()
note(f"ACTIONS to the result {count}, without the file dialogs' own clicks")
finish(clip.parent)
note(f"ACTIONS in all {count}")
print(f"  {sum(count.values())} actions in all")
