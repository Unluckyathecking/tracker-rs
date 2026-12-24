"""How far slides are followed once a student has drawn the circle.

    drawn.py PROGRAM CLIPS OUT

Each film of the sliding block, and the slow heavy ball, is followed from the first frame where
the whole object shows. The circle is centred on the outline's middle and has its area, as if
dragged from the middle to the edge, then 10 % too small and 10 % too large.

Fixed before any answer was seen. A film is followed to the end if the last mark is at most three
frames before the last one that shows the whole object. A mark is on the object as in still.py.
A mark off it counts as told if the program names it among the places to check.

Where a film with the true circle stops early, a new true circle is drawn at the frame it stopped
at, where the window leaves the student, and so on, at most CIRCLES in all. The heavy ball's place
is known in five frames only, so there it is drawn at the next of these after the last mark.
"""
import json
import re

import still
from still import films

WAYS = (("true", 1.0), ("10 % small", 0.9), ("10 % large", 1.1))
CIRCLES = 6


def whole(film):
    """The frames that show all of the object, as far as they are known."""
    if not film["mask"]:
        return sorted(still.by_hand(film))
    return [k for k, shown in still.masks(film)
            if shown.sum() > 50 and not (shown[:2].any() or shown[-2:].any() or shown[:, :2].any() or shown[:, -2:].any())]


def off(film, marks):
    """The marked frames where the mark is not on the object, of those where its place is known."""
    if not film["mask"]:
        return [f for f, place in marks.items() if still.on_object(film, {f: place}) == (0, 1)]
    wrong = []
    for k, shown in still.masks(film):
        if k in marks and shown.sum() > 50:
            x, y = (round(v) for v in marks[k])
            if not (0 <= y < shown.shape[0] and 0 <= x < shown.shape[1] and shown[y, x]):
                wrong.append(k)
    return wrong


def told(text, marks):
    """The marked frames that the program asks the student to check."""
    found = re.search(r"Check the last (\d+) places? before this", text)
    return set(sorted(marks)[-int(found[1]):]) if found else set()


def circle(film, frame):
    """The true circle at a frame, or None if the whole object isn't known to show there."""
    if not film["mask"]:
        return still.by_hand(film).get(frame)
    shown = next((shown for k, shown in still.masks(film) if k == frame), None)
    if shown is None or shown.sum() <= 50:
        return None
    ys, xs = still.np.nonzero(shown)
    return xs.mean(), ys.mean(), still.math.sqrt(shown.sum() / still.math.pi)


def look(film, name, first, place, frames):
    x, y, radius = place
    r = still.follow(film, name, (x, y), radius, first)
    text = (still.out / f"{name}.txt").read_text()
    said = [t for t in text.splitlines() if t.startswith(("Stopped", "Check", "Error", "Warning"))]
    stopped = re.search(r"Stopped at frame (\d+)", text)
    row = {"first": first, "marks": r["marks"], "good": r.get("good", 0), "known": r.get("known", 0), "said": said,
           "stopped": int(stopped[1]) if stopped else None, "last": None, "end": False, "off": 0, "silent": 0}
    if not r["marks"]:
        return row
    saved = json.loads((still.out / f"{name}.motion").read_text())["objects"][0]["marks"]
    marks = {int(f): (m["pixel"]["x"], m["pixel"]["y"]) for f, m in saved.items()}
    wrong = off(film, marks)
    return row | {"last": max(marks), "end": max(marks) >= frames[-1] - 3, "off": len(wrong), "silent": len(set(wrong) - told(text, marks))}


def again(film, r, frames):
    """New circles after each early stop."""
    rows = []
    while not r["end"] and r["stopped"] is not None and len(rows) + 1 < CIRCLES:
        frame = r["stopped"] if film["mask"] else next((f for f in frames if f > (r["last"] or r["first"])), None)
        if frame not in frames:
            break
        r = look(film, f"{film['name']}-again-{len(rows) + 1}", frame, circle(film, frame), frames)
        rows.append(r)
    return rows


def shown(r):
    return (f"from {r['first']}, marks {r['marks']}, last {r['last']}, on it {r['good']} of {r['known']}, off it {r['off']}, "
            f"of these not told {r['silent']}, to the end {r['end']}, says: {' '.join(r['said']) or 'nothing'}")


def main():
    rows = []
    for film in films.FILMS:
        if film["setup"] not in ("sliding block", "slow heavy ball"):
            continue
        first, x, y, radius = still.start(film)
        frames = [f for f in whole(film) if f >= first]
        print(f"DRAWN {film['setup']} {film['name']}: whole in {len(frames)} known frames, {first} to {frames[-1]}")
        for way, share in WAYS:
            r = look(film, f"{film['name']}-{way.replace(' % ', '-')}", first, (x, y, radius * share), frames)
            later = again(film, r, frames) if share == 1 else []
            rows.append({"film": film["name"], "setup": film["setup"], "way": way, "whole": len(frames), "again": later, **r})
            print(f"DRAWN   {way}: {shown(r)}")
            for n, more in enumerate(later):
                print(f"DRAWN     circle {n + 2}: {shown(more)}")
    (still.out / "drawn.json").write_text(json.dumps(rows, default=float, indent=1))
    for setup in ("sliding block", "slow heavy ball"):
        for way, _ in WAYS:
            those = [r for r in rows if (r["setup"], r["way"]) == (setup, way)]
            print(f"DRAWN ALL {setup}, {way}: {len(those)} films, to the end {sum(r['end'] for r in those)}, lost with a message {sum(not r['end'] and r['stopped'] is not None for r in those)}, "
                  f"ended early without one {sum(not r['end'] and r['stopped'] is None for r in those)}, with a mark off it and not told {sum(r['silent'] > 0 for r in those)}, "
                  f"marks {sum(r['marks'] for r in those)} of {sum(r['whole'] for r in those)} frames")


main()
