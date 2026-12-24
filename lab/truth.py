"""Time and true place in each picture searched: truth.py <results csv> <name> <notes>."""
import sys
from pathlib import Path

tools = {"__file__": str(Path(__file__).parent / "real_clips" / "score.py")}
exec((Path(__file__).parent / "real_clips" / "score.py").read_text().split("what, which, first")[0], tools)
known = tools["places"](sys.argv[2], Path(sys.argv[3]))
for r in tools["rows"](sys.argv[1]):
    if int(r["frame"]) in known:
        print(r["time"], *known[int(r["frame"])])
