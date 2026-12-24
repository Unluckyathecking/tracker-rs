"""How far the errors of neighbouring frames go together.

    links.py ROWS.csv                    rows from the `links` example
    links.py ROWS.csv --against B.csv    take the places in B as the true ones

Across and down are counted together. The columns are

  offset   the mean error of a clip, beyond that of the click (root mean square, px)
  turning  an error that stays put on the object and turns with it. Only where the name
           says how fast the object spins. Without spin it is part of the offset.
  size     what is left of the error about the mean, and what the tracker says it is
  about the mean      link at 1, 2, 3, 4, 5, 10 and 20 frames, with the offset taken off
  about offset, turn  the same with the turning part taken off too
  about a parabola    what a fit is left with
  g, v     how many times larger the error of the fitted acceleration and speed is than
           separate errors of this size would make it
  12 20 30 the link and its uncertainty from the places alone, cut into pieces of so many
           frames with a cubic taken off each

A link is the correlation between the errors of two frames that far apart. Taking a mean or
a curve off makes even separate errors look a little opposed. That is allowed for, so they
give 0.

Without the truth, the first columns cannot be had: a wrong curve would look like a link.
But any smooth path is close to a cubic over a short piece. What the cubic misses grows about
16 times when a piece is twice as long, and a real link stays the same. So trust the link
where `12 20 30` agree, and where they climb only the shortest, if any. Errors that change
slowly over a whole clip follow the cubic too, and are lost.

--against gives the link of the difference between two tracks, not of the error in one.
What goes wrong the same way in both cancels, and what each does by itself adds up.
"""

import csv
import re
import sys
from collections import defaultdict

import numpy as np

LAGS = 21
SHOWN = (1, 2, 3, 4, 5, 10, 20)
LOST = 3.0  # pixels: then it follows something else
FEWEST = 12


def clips(path):
    """Columns x, y, true x, true y, stated x, stated y for every frame of each clip."""
    rows = defaultdict(list)
    with open(path) as file:
        for case, clip, *numbers in csv.reader(file):
            rows[case, int(clip)].append([float(n) if n else np.nan for n in numbers])
    out = {}
    for key, found in rows.items():
        found = np.array(found)
        frames = found[:, 0].astype(int) - int(found[0, 0])
        full = np.full((frames[-1] + 1, 6), np.nan)
        full[frames, : found.shape[1] - 1] = found[:, 1:]
        out[key] = full
    return out


class Links:
    """Products of errors k frames apart, summed over clips."""

    def __init__(self):
        self.seen, self.alone = np.zeros(LAGS), np.zeros(LAGS)

    def add(self, error, design):
        """Errors at each frame and axis, less the best mix of the columns of `design`."""
        n = len(error)
        flat = error.T.ravel()
        ok = ~np.isnan(flat)
        x = design[ok]
        inverse = np.linalg.pinv(x)
        left = np.full(2 * n, np.nan)
        left[ok] = flat[ok] - x @ (inverse @ flat[ok])
        # What separate errors of size 1 would leave.
        kept = np.zeros((2 * n, 2 * n))
        kept[np.ix_(ok, ok)] = np.eye(ok.sum()) - x @ inverse
        for axis in (slice(0, n), slice(n, 2 * n)):
            r, m = left[axis], kept[axis, axis]
            for k in range(min(LAGS, n)):
                self.seen[k] += np.nansum(r[: n - k] * r[k:])
                self.alone[k] += np.trace(m, k)
        return inverse @ flat[ok]

    def size(self):
        return (self.seen[0] / self.alone[0]) ** 0.5

    def at(self, k):
        # Errors that go together make the mean and the curve follow them, so this errs
        # a little low for slow links.
        return (self.seen[k] - self.alone[k] * self.size() ** 2) / self.seen[0]


def both(columns):
    """The same columns for each axis by itself."""
    zero = np.zeros_like(columns)
    return np.block([[columns, zero], [zero, columns]])


def turning(n, spin):
    t = spin * np.arange(1, n + 1)
    c, s = np.cos(t), np.sin(t)
    return np.vstack([np.column_stack([c, -s]), np.column_stack([s, c])])


def fit_errors(error):
    """Errors of a parabola's speed and acceleration, over what separate errors give."""
    out = []
    t = np.linspace(-1, 1, len(error))
    for e in error.T:
        ok = ~np.isnan(e)
        x = np.vander(t[ok], 3, increasing=True)
        inverse = np.linalg.pinv(x)
        found = inverse @ e[ok]
        scatter = ((e[ok] - x @ found) ** 2).sum() / (ok.sum() - 3)
        out.append(found / np.sqrt(scatter * (inverse**2).sum(axis=1)))
    return np.array(out)


FADES = np.arange(-0.5, 0.96, 0.05)
EXPECTED = {}


def expected(ok):
    """What links of each strength leave of the products, for a piece with these frames."""
    key = ok.tobytes()
    if key not in EXPECTED:
        n = len(ok)
        x = np.vander(np.linspace(-1, 1, n)[ok], 4)
        kept = np.zeros((n, n))
        kept[np.ix_(ok, ok)] = np.eye(len(x)) - x @ np.linalg.pinv(x)
        apart = np.abs(np.subtract.outer(np.arange(n), np.arange(n))).astype(float)
        left = [kept @ (fade**apart) @ kept for fade in FADES]
        EXPECTED[key] = np.array([[np.trace(m, k) for k in range(4)] for m in left])
    return EXPECTED[key]


def best_link(seen, wanted):
    shape = wanted[:, 1:] / wanted[:, :1]
    off = ((seen[1:] / seen[0] - shape) ** 2).sum(axis=1)
    k = int(np.argmin(off))
    if 0 < k < len(FADES) - 1:
        a, b, c = off[k - 1 : k + 2]
        return FADES[k] + 0.05 * 0.5 * (a - c) / (a - 2 * b + c)
    return FADES[k]


def from_pieces(places, length):
    """The evenly fading link that explains the places best, its uncertainty, and how many
    pieces they were cut into."""
    seen, wanted = [], []
    for p in places:
        for start in range(0, len(p) - length + 1, length):
            for piece in p[start : start + length].T:
                ok = ~np.isnan(piece)
                if ok.sum() < max(8, 0.7 * length):
                    continue
                x = np.vander(np.linspace(-1, 1, length)[ok], 4)
                left = np.zeros(length)
                left[ok] = piece[ok] - x @ (np.linalg.pinv(x) @ piece[ok])
                seen.append([(left[: length - k] * left[k:]).sum() for k in range(4)])
                wanted.append(expected(ok))
    if len(seen) < 4:
        return np.nan, np.nan, len(seen)
    seen, wanted = np.array(seen), np.array(wanted)
    rng = np.random.default_rng(1)
    draws = rng.integers(0, len(seen), (100, len(seen)))
    of = lambda i: best_link(seen[i].sum(axis=0), wanted[i].sum(axis=0))
    return of(np.arange(len(seen))), np.std([of(i) for i in draws]), len(seen)


def measure(name, group):
    """Everything about one case, from its clips."""
    known = not np.isnan(group[0][:, 2]).all()
    spin = re.search(r"spin=([\d.]+)", name)
    spin = float(spin[1]) if spin else 0.0
    # The first is the click, which tracking did not place.
    kept = []
    for full in group:
        error = full[:, :2] - full[:, 2:4]
        far = known and np.nanmax(np.abs(error - np.nanmedian(error, axis=0))) > LOST
        if not far and (~np.isnan(full[1:, 0])).sum() >= FEWEST:
            kept.append((full[1:, :2], (error - error[0])[1:], full[1:, 4:]))
    out = {"clips": len(kept), "lost": len(group) - len(kept)}
    if not kept:
        return out
    if known:
        mean, turn, curve = Links(), Links(), Links()
        offsets, turns, ratios = [], [], []
        for _, error, _ in kept:
            n = len(error)
            one = np.ones((n, 1))
            mean.add(error, both(one))
            mix = turn.add(error, np.hstack([both(one), turning(n, spin)]))
            offsets.append(np.nanmean(error, axis=0) if spin == 0 else mix[:2])
            turns.append(mix[2:] if spin else np.zeros(2))
            curve.add(error, both(np.vander(np.linspace(-1, 1, n), 3)))
            ratios.append(fit_errors(error))
        rms = lambda v: float(np.sqrt(np.mean(np.square(v))))
        ratios = np.concatenate(ratios)
        out |= {
            "offset": rms(offsets),
            "turning": rms(turns),
            "size": mean.size(),
            "left": turn.size(),
            "stated": float(np.sqrt(np.nanmean(np.concatenate([s for *_, s in kept]) ** 2))),
            "mean": [mean.at(k) for k in SHOWN],
            "turn": [turn.at(k) for k in SHOWN],
            "curve": [curve.at(k) for k in SHOWN],
            "g": rms(ratios[:, 2]),
            "v": rms(ratios[:, 1]),
        }
    places = [p for p, *_ in kept]
    return out | {"pieces": [from_pieces(places, length) for length in (12, 20, 30)]}


HEAD = (
    f"{'':84}clips lost |offset turning  size  left stated |"
    + "".join(f" {'+' + str(k):>5}" for k in SHOWN) + " about the mean |"
    + "".join(f" {'+' + str(k):>5}" for k in SHOWN) + " about offset, turn |"
    + "".join(f" {'+' + str(k):>5}" for k in SHOWN) + " about a parabola |"
    + "    g    v |"
    + "".join(f"  link    ±  of {n}" for n in (12, 20, 30))
)


def text(name, m):
    line = f"{name:84}{m['clips']:5} {m['lost']:4} |"
    links = lambda values: "".join(f" {v:5.2f}" for v in values)
    if "size" in m:
        sizes = ("offset", "turning", "size", "left", "stated")
        line += "".join(f" {m[k]:6.4f}" for k in sizes) + " |"
        line += "|".join(links(m[k]) for k in ("mean", "turn", "curve"))
        line += f" | {m['g']:4.2f} {m['v']:4.2f} |"
    if "pieces" in m:
        line += "".join(f" {a:5.2f} {b:4.2f} {n:5}" for a, b, n in m["pieces"])
    return line


def main():
    args = sys.argv[1:]
    rows = clips(args[0])
    if "--against" in args:
        other = list(clips(args[args.index("--against") + 1]).values())
        assert len(other) == len(rows), "both files need the same clips in the same order"
        for full, b in zip(rows.values(), other):
            n = min(len(full), len(b))
            full[:, 2:4] = np.nan
            full[:n, 2:4] = b[:n, :2]
    groups = defaultdict(list)
    for (case, _), full in rows.items():
        groups[case].append(full)
    print(HEAD)
    for case, group in groups.items():
        print(text(case, measure(case, group)))


if __name__ == "__main__":
    main()
