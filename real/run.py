"""Follow the object in some published clips, for `measure/links.py`.

    run.py CLIPS NOTES NEW_FOLDER PROGRAM

Writes rows.csv with the program's own rows, changed only in the kind and number of the
clip, outline.csv with the outlines that came with the clips as the true places,
pictures.csv with the time of each picture and how much it differs from the one before,
and counts.txt. Who made the clips is said in `fetch.sh`.
"""
import csv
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
KINDS = {"a-slr": ("camera drops", 20), "a-phone": ("phone drops", 20), "b-pend": ("swings", 110), "b-slid": ("sliding blocks", 58),
         "e": ("slow swing", 70)}
LAST = 10**9


def trials(clips):
    for name, click in DROPS.items():
        yield name, next(clips.glob(f"{name}.m*")), *click, LAST
    for path in sorted(clips.glob("b-*-click.txt")):
        name = path.name.removesuffix("-click.txt")
        yield name, clips / f"{name}-video.mp4", *map(float, path.read_text().split()), LAST
    yield "e", clips / "e.webm", 1703, 614, 600, 1820


def pictures(clip):
    """Seconds of each picture, and its mean difference in brightness from the last."""
    text = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(clip), "-vf",
                           "scale=480:-2,format=gray,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-",
                           "-fps_mode", "passthrough", "-f", "null", "-"], check=True, capture_output=True, text=True, timeout=600).stdout
    times = [part.split()[0] for part in text.split("pts_time:")[1:]]
    changes = [line.split("=")[1] for line in text.splitlines() if line.startswith("lavfi")]
    return zip(times, changes)


def main():
    clips, notes, out, program = map(Path, sys.argv[1:5])
    out.mkdir()
    seen = {}
    with open(out / "rows.csv", "w") as rows, open(out / "outline.csv", "w") as true, open(out / "pictures.csv", "w") as shown, \
            open(out / "counts.txt", "w") as counts:
        for name, clip, frame, x, y, last in trials(clips):
            kind, radius = next(k for start, k in KINDS.items() if name.startswith(start))
            number = seen[kind] = seen.get(kind, -1) + 1
            done = subprocess.run([program.resolve(), "follow", clip, f"{frame:.0f}", str(x), str(y), str(radius), str(last)], capture_output=True, text=True)
            found = [line.split(",", 2)[2] for line in done.stdout.splitlines()]
            rows.writelines(f"{kind},{number},{line}\n" for line in found)
            print(f"{kind},{number},{name},{len(found)},{'ended' if done.returncode == 0 else 'failed'}", file=counts)
            outline = notes / f"{name}-outline.csv"
            places = {int(r["frame"]): r for r in csv.DictReader(open(outline)) if r["at_edge"] == "0"} if outline.exists() else {}
            for line in found:
                n = int(line.split(",")[0])
                if n in places:
                    true.write(f"{kind},{number},{n},{places[n]['x']},{places[n]['y']},,,,\n")
            for i, (time, change) in enumerate(pictures(clip)):
                shown.write(f"{kind},{number},{i},{time},{change}\n")
    print((out / "counts.txt").read_text())


main()
