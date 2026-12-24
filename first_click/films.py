"""The films, which half each is in, and which frames are clicked.

    films.py unpack CLIPS

Films from one room or set-up are always in the same half. `first` holds every film that
was used while the rule for the size was being chosen, and all others from the same set-ups.
`second` holds the held-back films, counted once, when the rule is finished. `after` holds
the films that were chosen after that.
"""
import csv
import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
LIMIT = 200_000_000


def film(name, file, setup, falling, member=None, mask=None, half="first"):
    return {"name": name, "file": file, "setup": setup, "falling": falling, "member": member, "mask": mask, "half": half}


A = [film(f"a-slr-{n:02}", f"a-slr-{n:02}.mov", "falling ball, board", True,
          ("a.zip", f"Experimental_acquisition_DSLR_Reduced/Free Fall/DSC_{n:04}.MOV")) for n in (2, 3, 4, 7, 9, 10)]
A += [film(f"a-phone-{n:02}", f"a-phone-{n:02}.mp4", "falling ball, board", True,
           ("a.zip", f"Experimental_acquisition_Smartphone/Free_fall/{n:02}.mp4")) for n in (2, 3, 5, 7, 9, 10)]


def outlined(kind, size, n):
    folder = f"output_selected/{kind}/{'pendulum_' if kind == 'pendulum' else ''}{size}/{n:02}"
    name = f"b-{kind[:4]}-{size}-{n:02}"
    setup = "swinging ball" if kind == "pendulum" else "sliding block"
    return film(name, f"{name}.mp4", setup, False, ("b.zip", f"{folder}/video.mp4"), ("b.zip", f"{folder}/masks.mp4"))


B = [outlined("pendulum", size, n) for size, those in ((45, (1, 2, 3)), (90, (1, 3, 4)), (150, (3, 4, 5))) for n in those]
B += [outlined("sliding_block", size, n) for size in ("low", "mid", "high") for n in (1, 4, 5)]
E = [film("e-ball", "e.webm", "slow heavy ball", False)]


def listed():
    """The held-back films: named, framed and outlined by hand before any program ran on them.

    The lists are added only for the one count of those films. Their films are fetched by second.sh.
    """
    lists = [HERE / name for name in ("second.json", "second-addition.json")]
    rows = [row for each in lists if each.exists() for row in json.loads(each.read_text())]
    if not rows:
        return []
    known = json.loads((HERE / "second-public.json").read_text())
    return [film(r["name"], f"{r['name']}.mp4", f"{r['line']}: {r['place']}", True, half="second")
            | {"long": r["line"] == "longer", "ball": r["object"].endswith(" ball"), "known": known[r["name"]], "outlines": {int(f): points for f, points in r["frames"].items()}} for r in rows]


def after():
    """The films chosen after the rule was frozen, counted once and on lines of their own."""
    path = HERE / "after.json"
    rows = json.loads(path.read_text()) if path.exists() else []
    return [film(r["name"], f"{r['name']}.mp4", f"{r['line']}: {r['place']}", r["falling"], half="after")
            | {"long": r["line"] == "longer", "ball": r["object"].endswith(" ball"), "outlines": {int(f): points for f, points in r["frames"].items()}} for r in rows]


FILMS = A + B + E + listed() + after()

# Its ring is marked by hand in these frames. The ball below it is cut off by the picture.
E_FRAMES = {1704: 647, 1706: 728, 1709: 849, 1711: 992, 1740: 625}


def size(path):
    """Width and height as shown, after any turn that the file asks for."""
    text = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                           "stream=width,height:stream_side_data=rotation", "-of", "json", str(path)],
                          check=True, capture_output=True, text=True, timeout=60).stdout
    stream = json.loads(text)["streams"][0]
    turns = [int(float(part["rotation"])) for part in stream.get("side_data_list", []) if "rotation" in part]
    w, h = stream["width"], stream["height"]
    return (h, w) if any(turn % 180 for turn in turns) else (w, h)


def pictures(path, frames, form="bgr24"):
    """These frames, upright, by number."""
    w, h = size(path)
    deep = 3 if form == "bgr24" else 1
    pick = "+".join(f"eq(n\\,{f})" for f in sorted(set(frames)))
    raw = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(path), "-vf", f"select={pick}", "-fps_mode",
                          "passthrough", "-frames:v", str(len(set(frames))), "-pix_fmt", form, "-f", "rawvideo", "-"],
                         check=True, capture_output=True, timeout=300).stdout
    shape = (-1, h, w, 3) if deep == 3 else (-1, h, w)
    return dict(zip(sorted(set(frames)), np.frombuffer(raw, np.uint8).reshape(shape)))


def three(frames):
    """The first, middle and last, as a person might start anywhere."""
    frames = sorted(frames)
    return sorted({frames[0], frames[len(frames) // 2], frames[-1]})


def places(name):
    with open(HERE / "places.csv") as f:
        return {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in csv.DictReader(f) if r["name"] == name}


def chosen(film, clips):
    """Frames that show the whole object, where its place is known without the tracker."""
    if film["name"] == "e-ball":
        return three(E_FRAMES)
    if film["mask"]:
        w, h = 480, 270
        raw = subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-i", str(clips / f"{film['name']}-mask.mp4"), "-vf",
                              f"scale={w}:{h}:flags=area,format=gray", "-fps_mode", "passthrough", "-f", "rawvideo", "-"],
                             check=True, capture_output=True, timeout=300).stdout
        shown = np.frombuffer(raw, np.uint8).reshape(-1, h, w) > 24
        rim = shown[:, :3].any((1, 2)) | shown[:, -3:].any((1, 2)) | shown[:, :, :3].any((1, 2)) | shown[:, :, -3:].any((1, 2))
        return three(np.flatnonzero((shown.sum((1, 2)) >= 20) & ~rim).tolist())
    w, h = size(clips / film["file"])
    margin = 30
    return three([f for f, (x, y) in places(film["name"]).items() if margin <= x <= w - margin and margin <= y <= h - margin])


def unpack(to):
    wanted = [(film["member"], film["file"]) for film in FILMS if film["member"]]
    wanted += [(film["mask"], f"{film['name']}-mask.mp4") for film in FILMS if film["mask"]]
    for archive in ("a.zip", "b.zip"):
        with zipfile.ZipFile(to / archive) as z:
            for (where, member), name in wanted:
                if where != archive:
                    continue
                if z.getinfo(member).file_size > LIMIT:
                    sys.exit(f"{name} is too large")
                # Reading to the end also checks the member's own checksum.
                with z.open(member) as source, open(to / name, "xb") as out:
                    shutil.copyfileobj(source, out)


if __name__ == "__main__":
    unpack(Path(sys.argv[2]))
