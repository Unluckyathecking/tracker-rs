"""Mark a numbered clip by hand in the real window, much too quickly.

clicks.py FOLDER NAME WAY COMMAND...

Each click has a place of its own, so the saved project tells which click each mark
came from. The screen is read just before the button goes down and just after it
comes up. A mark is wrong if its frame was on neither look.

WAY is `quick` (many clicks), `play` (while playing), `jump` (just after a jump),
`pace` (as a careful person would, to see how long it takes), `gaps` (at a steady
speed, to see how fast a person may click), or `rate` (no clicks: how many pictures a
second reach the screen, and how long after a key).
"""

import json
import os
import random
import shutil
import statistics
import sys
import time
from pathlib import Path

import clip
import desk

folder, name, way, *command = sys.argv[1:]
folder = Path(folder)
CELL = (clip.WIDTH - 2 * clip.EDGE) // clip.BITS
GAPS = [float(gap) for gap in os.environ.get("GAPS", "0.5 0.33 0.25 0.2 0.15 0.1 0.07 0.05").split()]
EACH, ROUNDS = 40, 60
random.seed(1)


def find_picture():
    """The green edge around the picture: left, top and scale, on the screen."""
    shot = desk.grab()
    width, height = shot.size
    data = shot.bgra

    def green(x, y):
        b, g, r = data[4 * (y * width + x) : 4 * (y * width + x) + 3]
        return g > 150 and r < 70 and b < 70

    across = [x for x in range(0, width, 2) if green(x, int(height * 0.5))]
    # Two edges and nothing between them.
    if not across:
        return None
    left, right = across[0], across[-1]
    if right - left < 200:
        return None
    middle = (left + right) // 2
    down = [y for y in range(height) if green(middle, y)]
    left = next(x for x in range(max(0, left - 3), width) if green(x, height // 2))
    right = next(x for x in range(min(width - 1, right + 3), 0, -1) if green(x, height // 2))
    scale = (right + 1 - left) / clip.WIDTH
    tall = (down[-1] + 1 - down[0]) / clip.HEIGHT if down else 0
    return (left, down[0], scale) if abs(tall - scale) < 0.03 * scale else None


def number(place):
    """The frame number that the screen shows."""
    left, top, scale = place
    y = top + scale * (clip.EDGE + clip.STRIP / 2)
    x = left + scale * (clip.EDGE + CELL / 2)
    shot = desk.grab((x, y, scale * CELL * (clip.BITS - 1) + 2, 1))
    levels = [shot.bgra[4 * min(int(scale * CELL * bit), shot.width - 1)] for bit in range(clip.BITS)]
    return sum((level > 128) << bit for bit, level in enumerate(levels))


def spot(count):
    """A place in the video that belongs to this click alone."""
    column, row = count % 38, count // 38
    return clip.TIMES * (24 + 16 * column), clip.TIMES * (72 + 14 * row)


def owner(pixel):
    """The click that a mark came from. None if no click was made there."""
    x, y = pixel["x"] / clip.TIMES, pixel["y"] / clip.TIMES
    count = 38 * round((y - 72) / 14) + round((x - 24) / 16)
    near = [part / clip.TIMES for part in spot(count)]
    return count if abs(x - near[0]) < 4 and abs(y - near[1]) < 4 else None


def on_screen(place, at):
    left, top, scale = place
    return left + scale * at[0], top + scale * at[1]


project = folder / f"{name}-{way}.motion"
shutil.copy(folder / "clean.motion", project)
log = open(folder / f"{name}-{way}.log", "w+b")
program = desk.start([*command, str(project)], log)
looks = []
try:
    place = desk.wait("the picture", find_picture)
    desk.fill()
    time.sleep(3)
    place = find_picture()
    print(f"picture at {place[0]}, {place[1]}, scale {place[2]:.2f}, frame {number(place)}")
    desk.save(folder / f"{name}-{way}-start.png")
    # "Mark by hand", from the right and the top of the screen.
    button = tuple(map(int, os.environ["BUTTON"].split()))
    if "SAYS_SLOW" in os.environ:
        # "OK" is in the same place, below what is said about a slow computer.
        desk.click(desk.width() - button[0], button[1])
        time.sleep(4)
    desk.click(desk.width() - button[0], button[1])
    time.sleep(2)
    # The words above the picture may have changed its size.
    place = find_picture()
    desk.save(folder / f"{name}-{way}-ready.png")

    def shoot(count, held=0.0):
        """Click, and note what the screen showed before and after."""
        desk.move(*on_screen(place, spot(count)))
        before = number(place)
        begin = time.time()
        desk.press(True)
        time.sleep(held)
        desk.press(False)
        after = number(place)
        looks.append((before, after, begin))

    # How long a picture takes here, so that some clicks are too early and some are not.
    beat = float(os.environ.get("BEAT", 0.1))

    def settle():
        time.sleep(2 + 2 * beat)

    if way != "rate":
        # The first mark opens the graph, which makes the picture smaller.
        shoot(0)
        # Or the magnifier may cover the number, now that the picture has moved.
        desk.move(desk.width() / 2, 5)
        settle()

        def moved_on():
            found = find_picture()
            return found if found and found != place and number(found) == 1 else None

        place = desk.wait("the second picture", moved_on)
        desk.save(folder / f"{name}-{way}-marked.png")
        # The picture moved under the mouse, so the magnifier may cover the number.
        desk.move(*on_screen(place, spot(1)))
        settle()

    def pause():
        time.sleep(random.choice((0, 0, 0.3, 0.6, 1, 1.5, 2, 3)) * beat)

    if way == "quick":
        for count in range(1, 5 * ROUNDS):
            shoot(count, random.choice((0, 0, 0.02)))
            pause()
    elif way == "play":
        # The first click comes while it plays, and the second after that.
        for count in range(1, 2 * ROUNDS, 2):
            desk.key("space")
            time.sleep(random.uniform(0.05, 0.15) + random.choice((0, beat)))
            shoot(count)
            pause()
            shoot(count + 1)
            pause()
    elif way == "jump":
        for count in range(1, 2 * ROUNDS, 2):
            for _ in range(random.randint(1, 2)):
                desk.key("Next")
            pause()
            shoot(count)
            pause()
            shoot(count + 1)
            pause()
    elif way == "refuse":
        # What a person sees after a click that came too early.
        shoot(1)
        time.sleep(0.1)
        shoot(2)
        begin = time.monotonic()
        for look in range(1, 9):
            time.sleep(max(0, begin + look * beat / 2 - time.monotonic()))
            desk.save(folder / f"{name}-refused-{look}.png")
    elif way == "burst":
        for count in range(1, 31):
            shoot(count)
            if count % 3 == 0:
                time.sleep(4 * beat + 0.5)
    elif way == "pace":
        waits = []
        for count in range(1, 101):
            now = number(place)
            shoot(count)
            begin = time.monotonic()
            while number(place) == now and time.monotonic() - begin < 3:
                pass
            waits.append(time.monotonic() - begin)
            time.sleep(0.3)
        waits.sort()
        print(
            f"next picture after {statistics.median(waits) * 1000:.0f} ms, "
            f"nine in ten within {waits[89] * 1000:.0f} ms, at most {waits[-1] * 1000:.0f} ms"
        )
    elif way == "gaps":
        for turn, gap in enumerate(GAPS):
            due = time.monotonic()
            for count in range(1 + EACH * turn, 1 + EACH * (turn + 1)):
                time.sleep(max(0, due - time.monotonic()))
                due += gap
                shoot(count)
            settle()
    elif way == "rate":
        waits = []
        for _ in range(20):
            now = number(place)
            begin = time.monotonic()
            desk.key("Right")
            while number(place) == now and time.monotonic() - begin < 5:
                pass
            waits.append(time.monotonic() - begin)
            time.sleep(0.4)
        desk.key("space")
        time.sleep(1)
        begin, first, changes = time.monotonic(), number(place), 0
        now = first
        while time.monotonic() - begin < 8:
            last, now = now, number(place)
            changes += now != last
        print(
            f"RESULT {name} rate: {changes / 8:.1f} new pictures a second while playing at "
            f"{(now - first) / 8:.1f} frames a second; after a key the next picture took "
            f"{statistics.median(waits) * 1000:.0f} ms, at most {max(waits) * 1000:.0f} ms"
        )
    settle()
    desk.save(folder / f"{name}-{way}-end.png")
    desk.key("s", ctrl=True)
    settle()
finally:
    ended = program.poll()
    program.kill()
    program.wait()
    log.seek(0)
    (folder / f"{name}-{way}.looks").write_text(json.dumps(looks))

print("program", "still running" if ended is None else f"ended with {ended}")
if way == "rate":
    sys.exit(0)
marks = json.loads(project.read_text())["objects"][0]["marks"]
wrong = between = elsewhere = 0
for frame, mark in marks.items():
    count = owner(mark["pixel"])
    if count is None or count >= len(looks):
        elsewhere += 1
        continue
    before, after, _ = looks[count]
    if int(frame) not in (before, after):
        wrong += 1
        print(f"  wrong: click {count} saved for {frame}, but the screen showed {before} then {after}")
    elif before != after:
        between += 1
if way == "gaps":
    kept = [owner(mark["pixel"]) for mark in marks.values()]
    for turn, gap in enumerate(GAPS):
        used = sum(count is not None and turn * EACH < count <= (turn + 1) * EACH for count in kept)
        print(f"RESULT {name} gaps: {used} of {EACH} clicks used at one each {gap * 1000:.0f} ms")
print(
    f"RESULT {name} {way}: {wrong} wrong of {len(marks)} saved, from {len(looks)} clicks; "
    f"{between} saved while the picture changed, {elsewhere} at a place where nobody clicked"
)
told = [line.split() for line in (folder / f"{name}-{way}.log").read_text(errors="replace").splitlines() if line]
downs = {line[1] for line in told if line[0] == "down" and line[-1] == "true"}
silent = set()
if downs:
    used = {line[1] for line in told if line[0] == "used"}
    refused = {line[1] for line in told if line[0] == "refused"}
    said = {nth for line in told if line[0] == "said" for nth in line[1:]}
    why = [line[2] for line in told if line[0] == "refused"]
    # What was refused for its frame had been about to be used.
    silent = downs - (used - refused) - said
    print(
        f"RESULT {name} {way}: {len(looks)} clicks made, {len(downs)} heard of on the picture; "
        f"{len(downs & (used - refused))} used, {len(downs & said)} said to be refused {dict((w, why.count(w)) for w in set(why))}, "
        f"{len(silent)} neither"
    )
# A mark that an unfair click replaced is lost, and cannot be counted here.
sys.exit(2 if wrong or elsewhere or silent else 0)
