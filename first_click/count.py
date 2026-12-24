"""Count what one click does.

    count.py clicks HALF CLIPS NOTES           writes the clicks
    count.py table HALF NOTES ANSWERS COMMIT   prints the numbers

Fixed before any answer was seen:

Clicks. In each film, three frames: the first, middle and last that show the whole object
and where its place is known without the tracker. In each frame, thirteen clicks: the
middle, four at 0.8 of the way from the middle to the edge (right, down, left, up), and eight
just off the object, all round it, at 1.3 of the way. Clicks outside the picture are left
out. The way to the edge is measured in that direction, so a long or square object is treated
by its own shape. (The four slanting clicks off the object were added after the first run was
started, and before any of its answers were seen.)

Answers, each click by itself, before anything is followed:
  right   placed without a question, the middle within a quarter of the object's radius and
          the radius between 3/4 and 4/3 of it. The radius of an object that is not round is
          that of a circle of the same area.
  rough   placed without a question, on the object, but not that close.
  WRONG   placed without a question, and off the object. This is a failure, whether the
          click was on the object or beside it. No warning exists before following starts.
  picks   it asks which of a few outlines was meant.
  far     it asks whether the one outline it found, far from the click, is the object.
  none    it says that nothing is there, or asks for a circle to be drawn.

What a question costs, when the right outline is
  first   the first one shown: one more click.
  later   another of those shown: two.
  drawn   not shown at all: the student must draw it, or click again.

Held-back films only (called "second" in the commands). The outline is drawn by hand, and the middle is the middle of its area. An
object more than 1.3 times as long as it is wide is counted on lines of its own, and only by
whether the mark is on it: "right" and an outline that would do then mean no more than that.

Questions, asked for before the first count of a new rule. In total and for each set-up, with
clicks on the object (middle and edge) and beside it on lines of their own: how many led to a
question that shows outlines (picks or far), and of those, how often the first outline, a later
one or none was right, by the same limits as a right mark. "none" answers show no outline, so
they are listed beside the questions and not among them.

Several outlines, also asked for before that count. Of the questions, how many offer more than
one outline. These are split by whether the click lies inside two or more of the offered
circles, and in each part it says how often the first one was wrong, by the same limits.

A hurried student, asked for before any answer of the new rule on a real film was seen. Someone who says yes to the
first outline of every question gets that one, so it is judged as a mark: right, rough or WRONG (its middle is
off the object). "both" adds the marks that are WRONG without a question. "never" says how many questions with
outlines don't offer the right one at all, by the limits of a right mark. Set-ups with something falling or
thrown have lines of their own, on and beside the object.

Held-back films: they were fixed in two steps, second.json and later second-addition.json, both
before any program ran on them; nothing is added after that. Each set-up with balls has its own line,
and they are never added up, so that one cannot hide the other.

Names that were public. Most of the held-back films stood on a list in a public branch before the count: by
name only, or with the frames and roughly where the object is. second-public.json says which. So they are held
back, and no more than that is claimed. Above the numbers stands how many, what the author of the rule states
in their own words, and what a search of their work found (second-statement.txt).
The main figures are given with and without all of these films, and the worse of the two is the one
quoted, figure by figure: the smaller share right, the larger share silently wrong, the larger share of
questions ("none" is among them). Shares are of the clicks in that line, and the counts and the number
of films always stand beside them. If no film is left, the figure with all films is quoted.

The number of WRONG and how often it asks or finds nothing are always given together, as a program that
always asks is never wrong. No average is given.
"""
import csv
import json
import re
import sys
from collections import Counter
from pathlib import Path

import numpy as np

import films

WAYS = {"right": (1, 0), "down": (0, 1), "left": (-1, 0), "up": (0, -1)}
HALF = 0.5**0.5
SLANTS = {"right down": (HALF, HALF), "left down": (-HALF, HALF), "left up": (-HALF, -HALF), "right up": (HALF, -HALF)}
KINDS = {"edge": (0.8, WAYS), "off": (1.3, WAYS | SLANTS)}
ANSWERS = ("right", "rough", "WRONG", "picks", "far", "none")
ASKS = ("picks", "far", "none")
COSTS = ("first", "later", "drawn")
TITLES = {"first": "first half", "second": "held-back films", "after": "films chosen after the freeze, not part of the held-back films, no swings"}
CLOSE, SMALL = 0.25, 0.75


def capsule(shape, x1, y1, x2, y2, radius):
    """A ball, or the streak it leaves when it moves while the picture is taken."""
    ys, xs = np.mgrid[:shape[0], :shape[1]].astype(float)
    dx, dy = x2 - x1, y2 - y1
    along = np.clip(((xs - x1) * dx + (ys - y1) * dy) / max(dx * dx + dy * dy, 1e-9), 0, 1)
    return np.hypot(xs - x1 - along * dx, ys - y1 - along * dy) <= radius


def polygon(shape, points):
    """The pixels inside an outline."""
    ys, xs = np.mgrid[:shape[0], :shape[1]].astype(float)
    shown = np.zeros(shape, bool)
    for (x1, y1), (x2, y2) in zip(points, points[1:] + points[:1]):
        if y1 != y2:
            shown ^= ((y1 > ys) != (y2 > ys)) & (xs < x1 + (ys - y1) * (x2 - x1) / (y2 - y1))
    return shown


def shapes(film, clips):
    """The object in each frame that is clicked: its pixels, middle and radius."""
    if "outlines" in film:
        w, h = films.size(clips / film["file"])
        for f, points in sorted(film["outlines"].items()):
            shown = polygon((h, w), points)
            ys, xs = np.nonzero(shown)
            yield f, shown, xs.mean(), ys.mean(), float(np.sqrt(shown.sum() / np.pi))
        return
    frames = films.chosen(film, clips)
    if film["mask"]:
        for f, mask in films.pictures(clips / f"{film['name']}-mask.mp4", frames, "gray").items():
            shown = mask > 127
            ys, xs = np.nonzero(shown)
            yield f, shown, xs.mean(), ys.mean(), float(np.sqrt(shown.sum() / np.pi))
        return
    w, h = films.size(clips / film["file"])
    with open(films.HERE / "marks.csv") as text:
        marks = {int(r["frame"]): r for r in csv.DictReader(text) if r["name"] == film["name"]}
    for f in frames:
        x1, y1, x2, y2, radius = (float(marks[f][k]) for k in ("x1", "y1", "x2", "y2", "radius"))
        whole = float(np.sqrt(radius**2 + 2 * radius * np.hypot(x2 - x1, y2 - y1) / np.pi))
        yield f, capsule((h, w), x1, y1, x2, y2, radius), (x1 + x2) / 2, (y1 + y2) / 2, whole


def inside(shown, x, y):
    i, j = round(x), round(y)
    return 0 <= j < shown.shape[0] and 0 <= i < shown.shape[1] and bool(shown[j, i])


def to_edge(shown, x, y, way):
    far = 0.0
    while inside(shown, x + (far + 0.5) * way[0], y + (far + 0.5) * way[1]):
        far += 0.5
    return far


def clicks(half, clips, notes):
    rows, truth = [], []
    for film in films.FILMS:
        if film["half"] != half:
            continue
        for f, shown, x, y, radius in shapes(film, clips):
            np.save(notes / f"{film['name']}-{f}.npy", np.packbits(shown, axis=1))
            places = [("middle", "", x, y)]
            for kind, (share, ways) in KINDS.items():
                for name, way in ways.items():
                    far = share * to_edge(shown, x, y, way)
                    at = (x + far * way[0], y + far * way[1])
                    # A shape that is hollow or cut off can give a click that is not where it is meant.
                    if inside(shown, *at) == (kind == "edge"):
                        places.append((kind, name, *at))
            for kind, name, cx, cy in places:
                if 0 <= cx < shown.shape[1] and 0 <= cy < shown.shape[0]:
                    rows.append(f"{len(rows)},{film['file']},{f},{cx:.2f},{cy:.2f}")
                    truth.append({"film": film["name"], "setup": film["setup"], "falling": film["falling"], "frame": f, "kind": kind,
                                  "way": name, "long": film.get("long", False), "ball": film.get("ball", False), "known": film.get("known"), "x": x, "y": y, "radius": radius, "wide": shown.shape[1], "click": [cx, cy]})
    (notes / "clicks.csv").write_text("\n".join(rows) + "\n")
    (notes / "truth.json").write_text(json.dumps(truth))
    print(len(rows), "clicks")


def is_right(t, shown, x, y, radius):
    if t["long"]:
        return inside(shown, x, y)
    return np.hypot(x - t["x"], y - t["y"]) <= CLOSE * t["radius"] and SMALL <= radius / t["radius"] <= 1 / SMALL


def outlines(answer):
    """The circles that a question offers, in the order shown."""
    number = r"([-\d.e]+)"
    found = re.findall(rf"x: {number}, y: {number} }}, radius: {number}", answer)
    return [tuple(map(float, circle)) for circle in found]


def pixels(t, notes):
    return np.unpackbits(np.load(notes / f"{t['film']}-{t['frame']}.npy"), axis=1)[:, :t["wide"]]


def grade(t, shown, x, y, radius):
    """What a circle is worth as a mark."""
    if is_right(t, shown, x, y, radius):
        return "right"
    return "rough" if inside(shown, x, y) else "WRONG"


def judge(t, answer, notes):
    """What happened, what a question costs, and the mark placed."""
    shown = pixels(t, notes)
    if answer.startswith("Placed "):
        x, y, radius = map(float, answer[7:].split(","))
        return grade(t, shown, x, y, radius), None, (x, y, radius)
    offered = outlines(answer)
    if offered:
        good = [is_right(t, shown, *circle) for circle in offered]
        cost = "first" if good[0] else "later" if any(good) else "drawn"
        return "far" if answer.startswith("Far") else "picks", cost, None
    if answer == "Nothing":
        return "none", "drawn", None
    sys.exit(f"An answer this script does not know: {answer[:80]}")


def line(name, those):
    n = Counter(t["got"] for t in those)
    n.update(t["cost"] for t in those)
    counts = " ".join(f"{n[a]:>6}" for a in ANSWERS + COSTS)
    print(f"{name:34} {len(those):>6} {counts}")


def questions(name, those):
    """How often it asks, and what it offers first."""
    for title, part in (("on", [t for t in those if t["kind"] != "off"]), ("beside", [t for t in those if t["kind"] == "off"])):
        asked = Counter(t["cost"] for t in part if t["got"] in ("picks", "far"))
        nothing = sum(t["got"] == "none" for t in part)
        counts = " ".join(f"{n:>6}" for n in (len(part), asked.total(), *(asked[c] for c in COSTS), nothing))
        print(f"{name + ', ' + title:42} {counts}")


def several(name, those):
    """Questions with more than one outline: is the click in two of them, and is the first wrong?"""
    for title, part in (("on", [t for t in those if t["kind"] != "off"]), ("beside", [t for t in those if t["kind"] == "off"])):
        many = [t for t in part if len(t["offered"]) > 1]
        shared = [t for t in many if sum(np.hypot(t["click"][0] - x, t["click"][1] - y) <= r for x, y, r in t["offered"]) > 1]
        apart = [t for t in many if t not in shared]
        wrong = [sum(t["cost"] != "first" for t in group) for group in (shared, apart)]
        counts = " ".join(f"{n:>6}" for n in (sum(bool(t["offered"]) for t in part), len(many), len(shared), wrong[0], len(apart), wrong[1]))
        print(f"{name + ', ' + title:42} {counts}")


def hurried(name, those):
    """What someone gets who says yes to the first outline of every question."""
    if not those:
        return
    print(f"{name}: {len({t['film'] for t in those})} films, {len({t['setup'] for t in those})} set-up(s)")
    for title, part in (("all clicks", those), ("on the object", [t for t in those if t["kind"] != "off"]), ("beside it", [t for t in those if t["kind"] == "off"])):
        yes = Counter(t["yes"] for t in part if t["yes"])
        silent = sum(t["got"] == "WRONG" for t in part)
        never = sum(t["cost"] == "drawn" for t in part if t["yes"])
        counts = (len(part), yes.total(), never, yes["right"], yes["rough"], yes["WRONG"], silent, silent + yes["WRONG"], sum(t["got"] == "none" for t in part))
        print(f"  {title:32} " + " ".join(f"{n:>6}" for n in counts))


def leak(truth):
    """The figures with and without films whose names were public, and the worse of the two."""
    known = {t["film"]: t["known"] for t in truth}
    n = Counter(known.values())
    print(f"The name, the three frames and the rough position of the object were public for {n['places']} of the {len(known)} films, "
          f"and the name alone for {n['name']}. The author of the rule states whether they looked at them.")
    print((films.HERE / "second-statement.txt").read_text().strip())
    print(f"{'':42} {'with':>16} {'without':>16}   quoted")
    figures = (("right", ("right",), min), ("silently wrong", ("WRONG",), max), ("questions or nothing", ASKS, max))
    for long in sorted({t["long"] for t in truth}):
        for title, beside in (("on", False), ("beside", True)):
            every = [t for t in truth if t["long"] == long and (t["kind"] == "off") == beside]
            if not every:
                continue
            fresh = [t for t in every if t["known"] == "no"]
            for figure, answers, worse in figures:
                got = [(sum(t["got"] in answers for t in part), len(part)) for part in (every, fresh)]
                quoted = worse((g for g in got if g[1]), key=lambda g: g[0] / g[1])
                shown = [f"{a} of {b}" for a, b in got]
                name = f"{'longer' if long else 'compact'}, {title}, {figure}"
                print(f"{name:42} {shown[0]:>16} {shown[1]:>16}   {quoted[0]} of {quoted[1]}")


def balls(truth):
    those = [t for t in truth if t["ball"]]
    setups = {s: {t["film"] for t in those if t["setup"] == s} for s in dict.fromkeys(t["setup"] for t in those)}
    print(f"{sum(map(len, setups.values()))} balls in {len(setups)} set-ups, too few to say how it does with other balls:")
    for setup, own in setups.items():
        part = [t for t in those if t["setup"] == setup]
        line(f"balls, {setup.split(': ')[1]} ({len(own)})", part)
        line("  of these on the ball", [t for t in part if t["kind"] != "off"])


def table(half, notes, answers, commit):
    truth = json.loads((notes / "truth.json").read_text())
    told = dict(row.split("\t", 1) for row in answers.read_text().splitlines())
    if len(told) != len(truth):
        sys.exit("Some clicks have no answer")
    names = Counter()
    for k, t in enumerate(truth):
        t["answer"] = told[str(k)]
        t["got"], t["cost"], t["mark"] = judge(t, t["answer"], notes)
        t["offered"] = [] if t["mark"] else outlines(t["answer"])
        t["yes"] = grade(t, pixels(t, notes), *t["offered"][0]) if t["offered"] else None
        names[t["answer"].split("(")[0].split(" ")[0]] += 1
    (notes / "judged.json").write_text(json.dumps(truth, default=float))
    own = {t["film"] for t in truth}
    setups = {s: sorted({t["film"] for t in truth if t["setup"] == s}) for s in dict.fromkeys(t["setup"] for t in truth)}
    falling = {t["setup"] for t in truth if t["falling"]}
    print(f"{TITLES[half]}, program {commit}")
    print(f"{len(own)} films in {len(setups)} set-ups; {len(falling)} set-up(s) with something falling or thrown")
    if half == "second":
        leak(truth)
    print(f"{'':34} {'clicks':>6} " + " ".join(f"{a:>6}" for a in ANSWERS + COSTS))
    for long in sorted({t["long"] for t in truth}):
        print("longer objects, only on or off:" if long else "compact objects:")
        for kind, title in (("middle", "on the middle"), ("edge", "near the edge"), ("off", "just off the object")):
            line(title, [t for t in truth if t["kind"] == kind and t["long"] == long])
        line("all clicks", [t for t in truth if t["long"] == long])
    for setup, those in setups.items():
        line(f"{setup} ({len(those)})", [t for t in truth if t["setup"] == setup])
        line("  of these on the object", [t for t in truth if t["setup"] == setup and t["kind"] != "off"])
    if any(t["ball"] for t in truth):
        balls(truth)
    print(f"{'questions with outlines':42} {'clicks':>6} {'asked':>6} {'first':>6} {'later':>6} {'none':>6} {'empty':>6}")
    for long in sorted({t["long"] for t in truth}):
        questions("longer objects" if long else "compact objects", [t for t in truth if t["long"] == long])
    for setup in setups:
        questions(setup, [t for t in truth if t["setup"] == setup])
    print(f"{'questions with several outlines':42} {'asked':>6} {'many':>6} {'in two':>6} {'wrong':>6} {'not':>6} {'wrong':>6}")
    for long in sorted({t["long"] for t in truth}):
        several("longer objects" if long else "compact objects", [t for t in truth if t["long"] == long])
    for setup in setups:
        several(setup, [t for t in truth if t["setup"] == setup])
    print(f"{'yes to the first outline':34} {'clicks':>6} {'asked':>6} {'never':>6} {'right':>6} {'rough':>6} {'WRONG':>6} {'silent':>6} {'both':>6} {'empty':>6}")
    for long in sorted({t["long"] for t in truth}):
        hurried("longer objects" if long else "compact objects", [t for t in truth if t["long"] == long])
        falls = [t for t in truth if t["long"] == long and t["falling"]]
        hurried("falls and throws" + (", longer" if long else ""), falls)
        line("  the same, each answer", falls) if falls else None
    for setup in setups:
        hurried(setup, [t for t in truth if t["setup"] == setup])
    for way in WAYS | SLANTS:
        line(f"off, {way}", [t for t in truth if t["kind"] == "off" and t["way"] == way])
    for title, picked in (("is wrong", ("WRONG",)), ("asks or finds nothing", ASKS)):
        those = [t for t in truth if t["got"] in picked]
        print(f"{title}: {len(those)} of {len(truth)} clicks, in {len({t['film'] for t in those})} of {len(own)} films")
    print("answers by name:", dict(names))


if __name__ == "__main__":
    what, half, *rest = sys.argv[1:]
    if what == "clicks":
        clicks(half, *map(Path, rest))
    else:
        table(half, Path(rest[0]), Path(rest[1]), rest[2])
