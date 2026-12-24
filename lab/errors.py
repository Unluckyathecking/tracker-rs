"""How far each place found in a drop is from the authors' own: errors.py <notes> <results csv>..."""
import math
import sys
from pathlib import Path

score = Path(__file__).parent / "real_clips" / "score.py"
tools = {"__file__": str(score)}
exec(score.read_text().split("what, which, first")[0], tools)
for path in map(Path, sys.argv[2:]):
    name = path.stem.removesuffix("-chosen").removesuffix("-sized")
    known = tools["places"](name, Path(sys.argv[1]))
    found = {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in tools["rows"](path) if not r["missed"]}
    told = [f"{n}:{math.dist(found[n], known[n]):.1f}" if n in found else f"{n}:-" for n in sorted(known)]
    print(f"LAB OFF {path.stem:20} frame:px off", *told)
