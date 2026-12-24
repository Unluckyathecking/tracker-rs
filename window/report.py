"""Says whether each step could be done and, if not, what was on the screen then."""
import re

import screen

MOST = 60  # lines
OURS = set("file edit video track coordinates window help about tracker version open export data new point mass search fast".split())


class Stop(Exception):
    pass


def step(name, got, names=False):
    print(f"  {name}: {'yes' if got else 'no'}", flush=True)
    if not got:
        show(names)
        raise Stop(name)
    return got


def show(names=False):
    """The open windows, and the words read with their places. With `names`, words that may
    name somebody are given only as their number of letters."""
    for w in screen.windows():
        print(f"    window at {w.x}, {w.y}, {w.wide} by {w.high}: {screen.plain(w.title)}")
    lines = screen.words()
    print(f"    {sum(map(len, lines))} words read in {len(lines)} lines, each word with its middle:")
    for line in lines[:MOST]:
        parts = [(word if not names or word in OURS or re.search(r"\d", word) else f"({len(word)} letters)", x, y) for word, x, y in line]
        print("     " + screen.plain("".join(f" {word} [{x:.0f},{y:.0f}]" for word, x, y in parts)))
    if len(lines) > MOST:
        print(f"    and {len(lines) - MOST} lines more")
