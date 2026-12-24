"""How each clip was followed, against places that did not come from the tracker.

`score.py names <free|aside> <folder>` writes the trials to run, in four lists.
`score.py table <free|aside> <results> <notes> <commit>` prints the table for the
tracker at that commit. For the clips set
aside it prints totals alone, so that nobody can repair the tracker to suit them.

followed: found in at least 95 % of the pictures that show it, up to the last two.
wrong: any place further from the object than LIMIT.
asked: everything else, so the program stopped and said so.
"""
import csv
import math
import sys
from pathlib import Path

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


def clips(which):
    every = {f"{group}-{n:02}": n in aside for group, aside in ASIDE.items() for n in range(1, COUNT.get(group, 5) + 1)}
    every |= {"d": True, "clip-e-ball": False, "clip-e-hook": False}
    return [name for name, aside in every.items() if aside == (which == "aside")]


def trials(which):
    """Each clip with its size guessed, and with it given unless the guess was already right."""
    names = clips(which)
    return names + [f"{n}-sized" for n in names if not n.startswith("b-pend") and n != "clip-e-ball"]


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


def judge(trial, results, notes):
    name = trial.removesuffix("-sized")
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


def table(which, results, notes, commit):
    counts = {}
    for trial in trials(which):
        outcome, kept, known, worst = judge(trial, results, notes)
        given = trial.endswith("-sized")
        counts.setdefault((of(GROUPS, trial), given), []).append(outcome)
        if which == "free":
            print(f"{trial:22} {outcome:9} {kept:4} of {known:4} places, worst {worst:7.1f} px")
    tally = lambda all: "/".join(str(all.count(o)) for o in ("followed", "asked", "wrong"))
    print(f"\n{which} clips, tracker at {commit[:10]}: followed/asked/wrong\n{'':18}{'guessed':>10}{'given':>10}")
    if which == "free":
        for group in dict.fromkeys(GROUPS.values()):
            print(f"{group:18}" + "".join(f"{tally(counts.get((group, g), [])):>10}" for g in (False, True)))
    print(f"{'all':18}" + "".join(f"{tally([o for (_, given), os in counts.items() if given == g for o in os]):>10}" for g in (False, True)))


what, which, first, *rest = sys.argv[1:]
if which not in ("free", "aside"):
    sys.exit("Say free or aside.")
if what == "names":
    wanted = trials(which)
    for part in range(4):
        (Path(first) / f"{which}-{part}").write_text("\n".join(wanted[part::4]) + "\n")
else:
    table(which, Path(first), Path(rest[0]), rest[1])
