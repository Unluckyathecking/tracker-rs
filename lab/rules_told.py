"""How far each drop is followed: rules_told.py <notes> <label>=<results csv>..."""
import math
import sys
from pathlib import Path

score = Path(__file__).parent / "real_clips" / "score.py"
tools = {"__file__": str(score)}
exec(score.read_text().split("what, which, first")[0], tools)
notes = Path(sys.argv[1])
for word in sys.argv[2:]:
    label, path = word.split("=", 1)
    path = Path(path)
    if not path.exists():
        print(f"LAB {label:28} nothing written")
        continue
    name = path.stem.removesuffix("-chosen").removesuffix("-sized")
    known = tools["places"](name, notes)
    found = {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in tools["rows"](path) if not r["missed"]}
    shown = sorted(n for n in known if n >= min(found, default=0))
    line = []
    for n in shown[:60]:
        if n not in found:
            line.append(".")
        else:
            line.append("+" if math.dist(found[n], known[n]) <= tools["of"](tools["LIMIT"], name) else "X")
    good = line.count("+")
    print(f"LAB {label:28} {''.join(line)}  right {good}, wrong {line.count('X')}, refused {line.count('.')} from frame {shown[0]}")
