"""Copy the named clips out of the two archives, under names of our own."""
import shutil
import sys
import zipfile
from pathlib import Path

LIMIT = 40_000_000
to = Path(sys.argv[1])

A = {f"a-slr-{n:02}.mov": f"Experimental_acquisition_DSLR_Reduced/Free Fall/DSC_{n:04}.MOV" for n in range(1, 11)}
A |= {f"a-phone-{n:02}.mp4": f"Experimental_acquisition_Smartphone/Free_fall/{n:02}.mp4" for n in range(1, 11)}
B = {}
for kind, sizes in (("pendulum", (45, 90, 150)), ("sliding_block", ("low", "mid", "high"))):
    for size in sizes:
        folder = f"pendulum_{size}" if kind == "pendulum" else size
        for n in range(1, 6):
            for what in ("video", "masks"):
                B[f"b-{kind[:4]}-{size}-{n:02}-{what}.mp4"] = f"output_selected/{kind}/{folder}/{n:02}/{what}.mp4"

B |= {f"led-{n}s-{i:02}.mp4": f"output_selected/led/led_{n}s/{i:02}/video.mp4" for n in (2, 5, 10) for i in range(1, 6)}
B["b-parameters.json"] = "output_selected/parameters.json"

for archive, members in (("a.zip", A), ("b.zip", B)):
    with zipfile.ZipFile(to / archive) as z:
        for name, member in members.items():
            if z.getinfo(member).file_size > LIMIT:
                sys.exit(f"{member} is too large")
            # Reading to the end also checks the member's own checksum.
            with z.open(member) as source, open(to / name, "xb") as out:
                shutil.copyfileobj(source, out)
    print(f"{archive}: {len(members)} clips")
