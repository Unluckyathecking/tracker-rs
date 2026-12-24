"""Whether it is said that an object hardly moved, on published clips.

    still.py PROGRAM CLIPS OUT

Each free film is followed twice from the first frame where the whole object shows: from a bare
click on its middle, and with its true radius given, as if the student had drawn the circle.

Fixed before any answer was seen. "Followed well" means at least five marks, and at least two
frames where the true place is known, with the mark on the object in every one of them: inside the
outline the authors give, or for balls within 1.3 radii of the middle. The spread and the limit
are worked out here from the saved marks as the rule does, to see how close each film came. The
log gets totals by set-up. The rest goes into OUT.
"""
import csv
import json
import math
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "first_click"))
import films

SAID = "This object hardly moved in the picture. Is the circle round the right thing?"
program, clips, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]), Path(sys.argv[3])
out.mkdir(parents=True)


def masks(film):
    """Each frame's outline, one at a time."""
    path = clips / f"{film['name']}-mask.mp4"
    w, h = films.size(path)
    run = subprocess.Popen(["ffmpeg", "-v", "error", "-nostdin", "-i", str(path), "-pix_fmt", "gray", "-fps_mode",
                            "passthrough", "-f", "rawvideo", "-"], stdout=subprocess.PIPE)
    k = 0
    while len(raw := run.stdout.read(w * h)) == w * h:
        yield k, np.frombuffer(raw, np.uint8).reshape(h, w) > 127
        k += 1


def by_hand(film):
    with open(films.HERE / "marks.csv") as text:
        rows = [r for r in csv.DictReader(text) if r["name"] == film["name"]]
    return {int(r["frame"]): ((float(r["x1"]) + float(r["x2"])) / 2, (float(r["y1"]) + float(r["y2"])) / 2, float(r["radius"])) for r in rows}


def start(film):
    first = films.chosen(film, clips)[0]
    if not film["mask"]:
        return first, *by_hand(film)[first]
    shown = next(shown for k, shown in masks(film) if k == first)
    ys, xs = np.nonzero(shown)
    return first, xs.mean(), ys.mean(), math.sqrt(shown.sum() / math.pi)


def on_object(film, marks):
    """How many marks are on the object, of those where its place is known."""
    if film["mask"]:
        told = []
        for k, shown in masks(film):
            if k in marks and shown.sum() > 50:
                x, y = (round(v) for v in marks[k])
                told.append(0 <= y < shown.shape[0] and 0 <= x < shown.shape[1] and bool(shown[y, x]))
        return sum(told), len(told)
    known = by_hand(film)
    radius = next(iter(known.values()))[2]
    known = {f: place[:2] for f, place in known.items()} | films.places(film["name"])
    told = [math.dist(marks[f], known[f]) <= 1.3 * radius for f in marks if f in known]
    return sum(told), len(told)


def spread_and_limit(project):
    """As crates/core/src/analysis/still.rs, for a single run."""
    marks = list(project["objects"][0]["marks"].values())
    xs, ys = ([m["pixel"][k] for m in marks] for k in "xy")
    errors = sorted(e for m in marks if (e := math.sqrt(np.linalg.eigvalsh([[m["cov"]["xx"], m["cov"]["xy"]], [m["cov"]["xy"], m["cov"]["yy"]]])[-1])) > 0)
    click = max(0.5, max(project["clip"]["width"], project["clip"]["height"]) / 800)
    return math.hypot(max(xs) - min(xs), max(ys) - min(ys)), max(click, 24 * errors[len(errors) // 2] if errors else 0)


def follow(film, name, at, radius, first, more=()):
    project, table = out / f"{name}.motion", out / f"{name}.csv"
    words = [program, "track", clips / film["file"], "--at", f"{at[0]:.1f},{at[1]:.1f}", "--start", first, "--project", project, "--csv", table, *more]
    if radius:
        words += ["--radius", f"{radius:.1f}"]
    run = subprocess.run(list(map(str, words)), capture_output=True, text=True, timeout=900)
    (out / f"{name}.txt").write_text(run.stdout + run.stderr)
    if not project.exists():
        return {"marks": 0}
    again = subprocess.run([program, "export", project], capture_output=True, text=True, timeout=60)
    saved = json.loads(project.read_text())
    marks = {int(f): (m["pixel"]["x"], m["pixel"]["y"]) for f, m in saved["objects"][0]["marks"].items()}
    spread, limit = spread_and_limit(saved)
    good, known = on_object(film, marks)
    return {"marks": len(marks), "said": f"Warning: {SAID}" in run.stderr, "in table": SAID in table.read_text(), "in export": f"Warning: {SAID}" in again.stderr,
            "spread": spread, "limit": limit, "good": good, "known": known, "well": len(marks) >= 5 and known >= 2 and good == known}


def bad_click():
    """The click that took hold of the board, and then the ball itself."""
    film = next(f for f in films.FILMS if f["name"] == "a-slr-10")
    more = ("--scale", "10,543,1884.5,543=88cm", "--fit", "x=parabola")
    for name, radius in (("same click", None), ("with the ball's radius", 19.0)):
        r = follow(film, f"bad-{'drawn' if radius else 'click'}", (1828, 478), radius, 129, more)
        print(f"SAME CLIP, {name}: {json.dumps(r, default=float)}")
        text = (out / f"bad-{'drawn' if radius else 'click'}.txt").read_text()
        for row in text.splitlines():
            if row.startswith(("  ", "x =", "Warning", "Error")) or "positions" in row:
                print("   |", row)


def main():
    bad_click()
    rows = []
    for film in films.FILMS:
        first, x, y, radius = start(film)
        for way, given in (("bare click", None), ("true radius given", radius)):
            r = follow(film, f"{film['name']}-{'drawn' if given else 'click'}", (x, y), given, first)
            rows.append({"film": film["name"], "setup": film["setup"], "way": way, **r})
    (out / "all.json").write_text(json.dumps(rows, default=float, indent=1))
    groups = defaultdict(list)
    for r in rows:
        groups[r["way"], r["setup"]].append(r)
    for (way, setup), those in groups.items():
        followed = [r for r in those if r["marks"]]
        well = [r for r in followed if r["well"]]
        other = [r for r in followed if not r["well"]]
        near = min((r["spread"] / r["limit"] for r in well), default=math.nan)
        print(f"{way}, {setup}: {len(those)} films, {len(followed)} with marks. Followed well {len(well)}, of these told {sum(r['said'] for r in well)}, "
              f"smallest spread {near:.1f} limits. Not well {len(other)}, told {sum(r['said'] for r in other)}, "
              f"fewer than five marks {sum(r['marks'] < 5 for r in other)}, spread in limits {sorted(round(float(r['spread'] / r['limit']), 1) for r in other)}")
    odd = [r for r in rows if r["marks"] and (r["said"] != r["in table"] or r["said"] != r["in export"])]
    differs = [r for r in rows if r["marks"] and r["said"] != (r["marks"] >= 5 and r["spread"] <= r["limit"])]
    print(f"told in one place and not in another: {len(odd)}; not as worked out here: {len(differs)}")


if __name__ == "__main__":
    main()
