"""Mark a numbered clip by hand in the real window, much too quickly.

clicks.py FOLDER NAME WAY COMMAND...

Each click has a place of its own, so the saved project tells which click each mark
came from. The screen is read just before the button goes down and just after it
comes up. A mark is wrong if its frame was on neither look.

WAY is `quick` (many clicks), `play` (while playing), `jump` (just after a jump),
or `pace` (as a careful person would, to see how long it takes).
"""

import json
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
    return 24 + 16 * column, 72 + 14 * row


def owner(pixel):
    column, row = round((pixel["x"] - 24) / 16), round((pixel["y"] - 72) / 14)
    x, y = 24 + 16 * column, 72 + 14 * row
    assert abs(pixel["x"] - x) < 3 and abs(pixel["y"] - y) < 3, pixel
    return row * 38 + column


def on_screen(place, at):
    left, top, scale = place
    return left + scale * at[0], top + scale * at[1]


project = folder / f"{name}-{way}.optrack"
shutil.copy(folder / "clean.optrack", project)
log = open(folder / f"{name}-{way}.log", "w+b")
program = desk.start([*command, str(project)], log)
looks = []
try:
    place = desk.wait("the picture", find_picture)
    time.sleep(3)
    place = find_picture()
    print(f"picture at {place[0]}, {place[1]}, scale {place[2]:.2f}, frame {number(place)}")
    desk.save(folder / f"{name}-{way}-start.png")
    button = tuple(map(float, (folder / "button.txt").read_text().split()))
    desk.click(place[0] + clip.WIDTH * place[2] + button[0], button[1])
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

    def settle():
        time.sleep(2)

    if way == "quick":
        for count in range(300):
            shoot(count, random.choice((0, 0, 0.02)))
            time.sleep(random.choice((0, 0.01, 0.03, 0.06, 0.1, 0.2, 0.4)))
    elif way == "play":
        shoot(0)
        settle()
        for count in range(1, 60):
            desk.key("space")
            time.sleep(random.uniform(0.05, 0.6))
            shoot(count)
            time.sleep(random.choice((0.02, 0.1, 0.5)))
    elif way == "jump":
        for count in range(80):
            shoot(count)
            time.sleep(0.5)
            for _ in range(random.randint(1, 3)):
                desk.key("Next")
            time.sleep(random.choice((0, 0.01, 0.03, 0.06, 0.1, 0.2)))
    elif way == "pace":
        waits = []
        for count in range(100):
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
marks = json.loads(project.read_text())["objects"][0]["marks"]
wrong = between = 0
for frame, mark in marks.items():
    count = owner(mark["pixel"])
    before, after, _ = looks[count]
    if int(frame) not in (before, after):
        wrong += 1
        print(f"  wrong: click {count} saved for {frame}, but the screen showed {before} then {after}")
    elif before != after:
        between += 1
print(
    f"RESULT {name} {way}: {wrong} wrong of {len(marks)} saved, from {len(looks)} clicks; "
    f"{between} saved while the picture changed"
)
# A mark that an unfair click replaced is lost, and cannot be counted here.
sys.exit(2 if wrong else 0)
