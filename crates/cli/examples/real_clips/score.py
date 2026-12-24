"""How each clip was followed, against places that did not come from the tracker.

`score.py names <free|aside> <folder> <notes>` writes the trials to run, in four lists,
and where the object is known to be, for the clicks of the student in `student.rs`.
`score.py table <free|aside> <results> <notes> <commit>` prints the table for the
tracker at that commit. For the clips set
aside it prints totals alone, so that nobody can repair the tracker to suit them.

followed: found in at least 95 % of the pictures that show it, up to the last two.
wrong: any place further from the object than LIMIT.
asked: everything else, so the program stopped and said so.

Some versions ask which outline was clicked. That counts as asked. Two more columns
say how often the right outline was offered, and how it went once that was chosen.
That is told twice, with the middle of a right outline within half a radius of the
object's and within a quarter: see `ask.rs`.

The sliding blocks are also followed from the circle that has the middle and the area of
their outline in the first picture, and from that circle a tenth too small and too large.
What the program warns of is counted in `warned.py`.

A second table says what a student has to do, by the rules in `student.rs`, against
marking the whole clip by hand. A clip that takes as many clicks as that is no help.
It leaves out the ball and hook, whose place is known in only five pictures.
"""
import csv
import math
import sys
from collections import Counter
from pathlib import Path
from statistics import median

ASIDE = {"a-slr": [1, 5, 6, 8], "a-phone": [1, 4, 6, 8], "b-pend-45": [4, 5], "b-pend-90": [2, 5], "b-pend-150": [1, 2],
         "b-slid-low": [2, 3], "b-slid-mid": [2, 3], "b-slid-high": [2, 3]}
COUNT = {"a-slr": 10, "a-phone": 10}
GROUPS = {"a-slr": "A camera drops", "a-phone": "A phone drops", "b-pend": "B swings", "b-slid": "B sliding block",
          "d": "D spring", "clip-e": "E ball and hook"}
# Half the object's radius, in pixels.
LIMIT = {"a-slr": 10, "a-phone": 10, "b-pend": 55, "b-slid": 29, "d": 20, "clip-e-hook": 35, "clip-e-ball": 140}
# Marked by hand: the middle of the nut, and of the ring at the top of the ball.
NUT = {8: (211.5, 346), 120: (208, 330), 250: (209, 330.5), 380: (215.5, 325), 510: (202, 326), 640: (212.5, 317),
       770: (205.5, 312), 960: (218.5, 319)}
RING = {1704: (647, 589), 1706: (728, 589), 1709: (849, 589), 1711: (992, 589), 1740: (625, 589)}
BALL = {n: (x, 960) for n, (x, _) in RING.items()}
# The circles drawn from a block's outline, as `plan.rs` names them.
DRAWN = ("-outline", "-outline-small", "-outline-large")
# The two ways of scoring an offered outline, as `ask.rs` names them.
RULES = {"chosen": "half", "close": "quarter"}
HOW = ("guessed", "given", "drawn")


def clips(which):
    every = {f"{group}-{n:02}": n in aside for group, aside in ASIDE.items() for n in range(1, COUNT.get(group, 5) + 1)}
    every |= {"d": True, "clip-e-ball": False, "clip-e-hook": False}
    return [name for name, aside in every.items() if aside == (which == "aside")]


def trials(which):
    """Each clip with its size guessed, with it given unless the guess was already right, and with a circle drawn."""
    names = clips(which)
    sized = [f"{n}-sized" for n in names if not n.startswith("b-pend") and n != "clip-e-ball"]
    return names + sized + [n + way for n in names if n.startswith("b-slid") for way in DRAWN]


def of(table, name):
    return next(value for start, value in table.items() if name.startswith(start))


def rows(path):
    with open(path) as f:
        return list(csv.DictReader(f))


def places(name, notes):
    by_hand = {"d": NUT, "clip-e-hook": RING, "clip-e-ball": BALL}
    if name in by_hand:
        return by_hand[name]
    if name.startswith("a-"):
        whole = [r for r in rows(Path(__file__).with_name("a-places.csv")) if r["name"] == name]
    else:
        whole = [r for r in rows(notes / f"{name}-outline.csv") if r["at_edge"] == "0"]
    return {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in whole}


def clip(trial):
    for more in ("-chosen", "-close", "-sized", *reversed(DRAWN)):
        trial = trial.removesuffix(more)
    return trial


def judge(trial, results, notes):
    name = clip(trial)
    path = results / f"{trial}.csv"
    if not path.exists():
        return "asked", 0, 0, 0.0
    steps = rows(path)
    found = {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in steps[1:] if not r["missed"]}
    known = {n: at for n, at in places(name, notes).items() if n > int(steps[0]["frame"])}
    off = {n: math.dist(found[n], at) for n, at in known.items() if n in found}
    worst = max(off.values(), default=0.0)
    if worst > of(LIMIT, name):
        return "wrong", len(off), len(known), worst
    whole = len(off) >= 0.95 * len(known) and max(off, default=-3) >= max(known) - 2
    return "followed" if whole else "asked", len(off), len(known), worst


def taken_back(trial, results, notes):
    """How many places the program took back when it stopped, and the furthest off of those that are known."""
    path = results / f"{trial}.csv"
    back = [r for r in rows(path) if r["missed"] == "TakenBack"] if path.exists() else []
    known = places(clip(trial), notes)
    off = [math.dist((float(r["x"]), float(r["y"])), known[int(r["frame"])]) for r in back if int(r["frame"]) in known]
    return f", took back {len(back)}, worst {max(off, default=0.0):.1f} px" if back else ""


def offered(trial, results):
    path = results / f"{trial}-offered.csv"
    return rows(path) if path.exists() else None


def shown(outline):
    right = [RULES[rule] for rule in RULES if outline[rule] == "1"]
    return f"{float(outline['radius']):.0f}" + (f" ({float(outline['off']):.2f} radii off, right by {' and '.join(right)})" if right else "")


def tally(outcomes):
    return "/".join(str(outcomes.count(o)) for o in ("followed", "asked", "wrong"))


def line(name, counts):
    cells = [tally(counts.get(how, [])) for how in HOW]
    for rule in RULES:
        asked = counts.get(f"offered {rule}", [])
        cells += [f"{sum(asked)} of {len(asked)}", tally(counts.get(rule, []))]
    return f"{name:18}" + "".join(f"{c:>10}" for c in cells)


def table(which, results, notes, commit):
    counts, every = {}, {}
    for trial in trials(which):
        group = counts.setdefault(of(GROUPS, trial), {})
        choices = offered(trial, results)
        tries = [("given" if trial.endswith("-sized") else "drawn" if trial.endswith(DRAWN) else "guessed", trial)]
        if choices is not None:
            for rule in RULES:
                right = any(c[rule] == "1" for c in choices)
                tries += [(rule, f"{trial}-{rule}")] if right else []
                for into in (group, every):
                    into.setdefault(f"offered {rule}", []).append(right)
        for how, name in tries:
            outcome, kept, known, worst = judge(name, results, notes)
            for into in (group, every):
                into.setdefault(how, []).append(outcome)
            if which == "free":
                radii = ", ".join(shown(c) for c in choices or []) if how in HOW else ""
                print(f"{name:22} {outcome:9} {kept:4} of {known:4} places, worst {worst:7.1f} px" + taken_back(name, results, notes) + (f", offered {radii}" if radii else ""))
    print(f"\n{which} clips, tracker at {commit[:10]}: followed/asked/wrong")
    print("The right outline has its middle within half a radius, then within a quarter. The quarter allows the")
    print("edge error that the size rule does. It was fixed before scoring, but after seeing seven offsets.")
    print(f"{'':18}" + "".join(f"{h:>10}" for h in (*HOW, *("offered", "chosen") * len(RULES))))
    if which == "free":
        for group in dict.fromkeys(GROUPS.values()):
            print(line(group, counts.get(group, {})))
    print(line("all", every))


def student(which, results):
    """What a student does in each clip: the middle of five sets of clicks, and the range."""
    print(f"\nWhat a student does, {which} clips. Clicks for a complete track are the first, choices of an outline, those")
    print("after a stop and places by hand. Five sets of clicks: the middle one, and the least and most in brackets.")
    print("A clip marked * needs an outline chosen. Until the window offers outlines, its count is what the tracker could do,")
    print("not what a student gets. 'Giving up' marks all the rest by hand after the first click that adds nothing.")
    print(f"{'':16}{'clicks':>16}{'giving up':>14}{'all by hand':>13}{'stops':>12}{'longest run':>15}{'wrong places':>14}   verdict")
    groups = {}
    for name in clips(which):
        path = results / f"{name}-student.csv"
        if not path.exists():
            continue
        tries = rows(path)
        middle = lambda key: f"{median(int(t[key]) for t in tries):.0f} ({min(int(t[key]) for t in tries)}-{max(int(t[key]) for t in tries)})"
        alone = int(tries[0]["alone"])
        wrong = sum(float(t["worst"]) > of(LIMIT, name) for t in tries)
        clicks = median(int(t["total"]) for t in tries)
        chose = median(int(t["choices"]) for t in tries) > 0
        verdict = "no help" if clicks >= alone else f"saves {100 * (1 - clicks / alone):.0f} %"
        if clicks == 1 and not wrong:
            verdict = "one click"
        for group in (of(GROUPS, name), "all"):
            groups.setdefault(group, []).append((verdict.split()[0], clicks, alone, wrong > 0, median(int(t["gives_up"]) for t in tries), chose))
        if which == "free":
            after = max(int(t["after"]) for t in tries)
            late = f", {after} places kept after it left" if after and name.startswith("a-") else ""
            parts = "+".join(f"{median(int(t[k]) for t in tries):.0f}" for k in ("clicks", "choices", "by_hand"))
            print(f"{name + ' *' * chose:16}{middle('total'):>16}{middle('gives_up'):>14}{alone:>13}{middle('stops'):>12}{middle('longest'):>15}{f'{wrong} of 5':>14}   {verdict}"
                  f" (clicked + chose + by hand {parts}){late}")
    for group, told in sorted(groups.items(), key=lambda g: g[0] == "all"):
        if group == "all" or which == "free":
            kinds = Counter(verdict for verdict, *_ in told)
            print(f"{group:18}{len(told)} clips: one click {kinds['one']}, saves clicks {kinds['saves']}, no help {kinds['no']}, "
                  f"a wrong place {sum(t[3] for t in told)}; {sum(t[1] for t in told):.0f} clicks, {sum(t[4] for t in told):.0f} giving up, "
                  f"{sum(t[2] for t in told)} by hand; {sum(t[5] for t in told)} need an outline chosen")


def main():
    what, which, first, *rest = sys.argv[1:]
    if which not in ("free", "aside"):
        sys.exit("Say free or aside.")
    if what == "names":
        wanted = trials(which)
        for part in range(4):
            (Path(first) / f"{which}-{part}").write_text("\n".join(wanted[part::4]) + "\n")
        known = [(n, places(n, Path(rest[0]))) for n in clips(which) if n.startswith(("a-", "b-"))]
        with open(Path(first) / "known.csv", "a") as f:
            f.writelines(f"{n},{frame},{x},{y}\n" for n, at in known for frame, (x, y) in sorted(at.items()))
    else:
        table(which, Path(first), Path(rest[0]), rest[1])
        student(which, Path(first))


if __name__ == "__main__":
    main()
