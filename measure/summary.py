"""Middle and range of what links.py finds, over groups of the made-up cases."""

import re
import sys
from collections import defaultdict

import numpy as np

import links

groups = defaultdict(list)
for (case, _), full in links.clips(sys.argv[1]).items():
    groups[case].append(full)
found = {case: links.measure(case, group) for case, group in groups.items()}
usual = sys.argv[2]
grid = {case: m for case, m in found.items() if case.endswith(usual) and "size" in m}
sets = defaultdict(list)
for case, m in grid.items():
    codec = case.split()[0]
    sets[f"{codec}"].append(m)
    for what in ("texture", "radius", "speed"):
        value = re.search(rf"{what}=\S+", case)[0]
        sets[f"{codec} {value}"].append(m)
print("Middle, lowest and highest over the cases of each kind")
for name, ms in sets.items():
    line = f"{name:22}{len(ms):3} "
    for what, get in {
        "offset": lambda m: m["offset"],
        "turning": lambda m: m["turning"],
        "left": lambda m: m["left"],
        "mean +1": lambda m: m["mean"][0],
        "mean +5": lambda m: m["mean"][4],
        "turn +1": lambda m: m["turn"][0],
        "turn +2": lambda m: m["turn"][1],
        "turn +5": lambda m: m["turn"][4],
        "curve +1": lambda m: m["curve"][0],
        "g": lambda m: m["g"],
        "v": lambda m: m["v"],
        "12": lambda m: m["pieces"][0][0],
        "20": lambda m: m["pieces"][1][0],
    }.items():
        v = [get(m) for m in ms]
        line += f"| {what} {np.median(v):.3f} ({min(v):.3f} {max(v):.3f}) "
    print(line)
