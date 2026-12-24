"""Do the clicks do what they are meant to? Four checks, before anything is compared.

    check.py FOLDER_OF_CLIPS VERSION PROGRAM...

Where the program puts its zero, and which way its axes point, is read off a still ball in
two places. Nothing else is allowed for.
"""
import sys
import tempfile
from pathlib import Path

import numpy as np

import clips
import drive

NEAR = 1.0  # pixels
ASIDE = 6  # pixels, for the click that is meant to be off


def run(command, folder, name, aside=0):
    print(f"{name}, clicked {aside} px to the side")
    x, y = clips.path(name, 0)
    with drive.Program(command) as program, tempfile.TemporaryDirectory() as new:
        opened = program.open(folder / f"{name}.mp4")
        last, took = program.follow(x + aside, y, fast=False)
        rows = program.export(Path(new) / "table.txt")
    print(f"  opened in {opened:.2f} s, reached frame {last} in {took:.2f} s, {len(rows)} rows")
    drive.step("table has places", len(rows) > 1)
    return rows


def pixels(rows, still):
    """Their places as pixels, from where they put a ball at two known places."""
    out = []
    for axis in (0, 1):
        known = [clips.path(name, 0)[axis] for name in ("still-1", "still-2")]
        theirs = [np.median(s[:, axis + 1]) for s in still]
        scale = (theirs[1] - theirs[0]) / (known[1] - known[0])
        out.append((rows[:, axis + 1] - theirs[0]) / scale + known[0])
    return np.array(out).T


def worst(places, name):
    true = np.array([clips.path(name, n) for n in range(len(places))])
    return np.abs(places - true).max()


def main():
    folder, version, command = Path(sys.argv[1]), sys.argv[2], sys.argv[3:]
    with drive.Program(command) as program:
        program.version(version)
    still = [run(command, folder, name) for name in ("still-1", "still-2")]
    drive.step("two still places differ", all(abs(np.median(still[1][:, k]) - np.median(still[0][:, k])) > 1e-9 for k in (1, 2)))
    first, again, moved = (run(command, folder, "steady", aside) for aside in (0, 0, ASIDE))
    counts = [len(still[0]) == len(still[1]) == clips.STILL, len(first) == len(again) == clips.STEADY]
    rest = max(worst(pixels(s, still), name) for s, name in zip(still, ("still-1", "still-2")))
    steady = worst(pixels(first, still), "steady")
    same = min(len(first), len(again), len(moved))
    apart = np.abs(pixels(first, still)[:same] - pixels(again, still)[:same]).max()
    shift = np.median(pixels(moved, still)[:same, 0] - pixels(first, still)[:same, 0])
    checks = {
        f"1 places right: still ball within {rest:.2f} px, steady ball within {steady:.2f} px": max(rest, steady) <= NEAR,
        f"2 a row for each frame: still {len(still[0])} and {len(still[1])} of {clips.STILL}, steady {len(first)} of {clips.STEADY}": all(counts),
        f"3 a click {ASIDE} px aside moves the places: by {shift:.2f} px": abs(shift - ASIDE) <= ASIDE / 2,
        f"4 two runs agree: within {apart:.3f} px": apart <= 0.01,
    }
    for text, passed in checks.items():
        print(f"check {text}: {'passed' if passed else 'FAILED'}")
    return all(checks.values())


if __name__ == "__main__":
    try:
        sys.exit(0 if main() else 1)
    except drive.Stop as why:
        print(f"STOPPED at: {why}")
        sys.exit(2)
