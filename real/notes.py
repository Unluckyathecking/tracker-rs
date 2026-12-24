"""Follow the object in some published clips and keep what the program says about each.

    notes.py CLIPS NEW_FOLDER PROGRAM

Writes notes.txt: the kind and number of each clip, then the program's own words. Who
made the clips is said in `fetch.sh`.
"""
import subprocess
import sys
from pathlib import Path

# Frame and place clicked: the authors' own, to a whole pixel.
DROPS = {
    "a-slr-02": (236, 1820, 484),
    "a-slr-03": (183, 1804, 480),
    "a-slr-04": (188, 1807, 480),
    "a-slr-07": (168, 1827, 476),
    "a-slr-09": (172, 1838, 477),
    "a-slr-10": (129, 1828, 478),
    "a-phone-02": (16, 435, 76),
    "a-phone-03": (19, 440, 42),
    "a-phone-05": (8, 439, 60),
    "a-phone-07": (8, 434, 87),
    "a-phone-09": (10, 437, 119),
    "a-phone-10": (10, 436, 80),
}
# What each is called, and the radius of the object in pixels.
KINDS = {
    "a-slr": ("camera drops", 20),
    "a-phone": ("phone drops", 20),
    "b-pend": ("swings", 110),
    "b-slid": ("sliding blocks", 58),
    "e": ("slow swing", 70),
}


def trials(clips):
    for name, click in DROPS.items():
        yield name, next(clips.glob(f"{name}.m*")), *click, None
    for path in sorted(clips.glob("b-*-click.txt")):
        name = path.name.removesuffix("-click.txt")
        yield name, clips / f"{name}-video.mp4", *map(float, path.read_text().split()), None
    yield "e", clips / "e.webm", 1703, 614, 600, 1820


def main():
    clips, out, program = map(Path, sys.argv[1:4])
    out.mkdir()
    seen = {}
    with open(out / "notes.txt", "w") as notes:
        for name, clip, frame, x, y, last in trials(clips):
            kind, radius = next(k for start, k in KINDS.items() if name.startswith(start))
            number = seen[kind] = seen.get(kind, -1) + 1
            command = [program.resolve(), "track", clip, "--at", f"{x:.0f},{y:.0f}", "--radius", str(radius), "--start", f"{frame:.0f}"]
            command += ["--end", str(last)] if last else []
            done = subprocess.run(command, capture_output=True, text=True, timeout=600)
            print(f"## {kind},{number},{done.returncode}\n{done.stdout}{done.stderr}", file=notes)
    print(sum(seen.values()) + len(seen), "clips followed")


main()
