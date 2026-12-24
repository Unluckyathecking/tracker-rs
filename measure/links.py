"""How far the errors of neighbouring frames go together.

    links.py ROWS.csv                    rows from the `links` example
    links.py ROWS.csv --against B.csv    take the places in B as the true ones

The link at k frames is the correlation between the errors of two frames that far apart.
The mean error of each clip is taken off first, and is given by itself as the offset.

Without the truth, what is left about a curve cannot be told from a wrong curve. So this
uses differences instead: the 4th difference of the places is nothing for any path that is
a cubic over 5 frames, and turns errors that go together into a pattern of its own. The
link that explains the pattern best is given for the 3rd, 4th and 5th differences. If a
wrong path were behind it the three would disagree, as each order removes most of what is
left of a smooth path but none of the errors. The columns `d3 d4 d5` of clips whose truth is
known show how far that can be trusted.

A link so slow that it hardly changes over 6 frames is lost to differences as well. Compare
two files of one clip for that, with --against: the path is then the same in both. That
gives the link of the difference between two tracks, not of the error in one. What goes
wrong the same way in both files cancels, and what each does by itself adds up.
"""

import csv
import sys
from collections import defaultdict
from math import comb

import numpy as np

LAGS = 21
SHOWN = (1, 2, 3, 4, 5, 10, 20)
LOST = 3.0  # pixels: then it follows something else


def clips(path):
    rows = defaultdict(list)
    with open(path) as file:
        for case, clip, *numbers in csv.reader(file):
            rows[case, int(clip)].append([float(n) if n else np.nan for n in numbers])
    out = {}
    for key, found in rows.items():
        found = np.array(found)
        frames = found[:, 0].astype(int) - int(found[0, 0])
        full = np.full((frames[-1] + 1, found.shape[1] - 1), np.nan)
        full[frames] = found[:, 1:]
        out[key] = full
    return out


def products(x, lags=LAGS):
    """Sum and count of products of values k apart, leaving out gaps."""
    sums, counts = np.zeros(lags), np.zeros(lags)
    for k in range(min(lags, len(x))):
        p = x[: len(x) - k] * x[k:]
        ok = ~np.isnan(p)
        sums[k], counts[k] = p[ok].sum(), ok.sum()
    return sums, counts


def less_curve(x, degree):
    t = np.arange(len(x)) / len(x)
    ok = ~np.isnan(x)
    return x - np.polyval(np.polyfit(t[ok], x[ok], degree), t)


def covariance(parts):
    total = [sum(p[i] for p in parts) for i in (0, 1)]
    return total[0] / np.maximum(total[1], 1)


def links(errors):
    """Covariance at each lag, allowing for what taking off the mean does."""
    parts = [products(less_curve(e, 0)) for e in errors]
    raw = covariance(parts)
    true = raw.copy()
    n = np.mean([len(e) for e in errors])
    fade = 1 - np.arange(1, LAGS) / n
    for _ in range(50):
        true = raw + (true[0] + 2 * (true[1:] * fade).sum()) / n
    return true


def from_differences(series, order):
    """The link at 1 frame that explains the differences best, and the error's size."""
    seen = covariance([products(np.diff(s, order), 7) for s in series])
    # A difference of this order as weights on errors k apart.
    weight = {m: (-1) ** m * comb(2 * order, order + m) for m in range(-order, order + 1)}
    lag = np.arange(7)

    def pattern(own):
        return sum(w * own(np.abs(lag + m)) for m, w in weight.items())

    alone = pattern(lambda k: (k == 0).astype(float))
    best = None
    for fade in np.arange(0.0, 0.97, 0.02):
        shapes = [alone] if fade == 0 else [alone, pattern(lambda k: fade**k)]
        shapes = np.array(shapes).T
        size, *_ = np.linalg.lstsq(shapes, seen, rcond=None)
        if (size < 0).any():
            continue
        off = ((shapes @ size - seen) ** 2).sum()
        if best is None or off < best[0] * (1 - 1e-9):
            linked = size[1] if len(size) > 1 else 0.0
            best = off, linked * fade / size.sum(), size.sum() ** 0.5
    return best[1:] if best else (np.nan, np.nan)


def spread(clips_of, of, rng, draws=100):
    """How much a figure changes with the clips it comes from."""
    n = len(clips_of)
    if n < 4:
        return np.nan
    return np.std([of([clips_of[i] for i in rng.integers(0, n, n)]) for _ in range(draws)])


def line(name, axis, group):
    """One line of the table. Each clip is places, true places and stated uncertainty."""
    rng = np.random.default_rng(1)
    known = [p - t for p, t, _ in group] if not np.isnan(group[0][1]).all() else []
    kept, places, lost, offsets = [], [], 0, []
    for e, (p, _, _) in zip(known, group):
        if np.nanmax(np.abs(e - np.nanmedian(e))) > LOST:
            lost += 1
            continue
        # The first is the click, which tracking did not place.
        offsets.append(np.nanmean(e[1:]) - e[0])
        kept.append(e[1:])
        places.append(p[1:])
    text = f"{name:<86}{axis} {len(kept) or len(group):3} {lost:3}"
    if kept:
        cov = links(kept)
        size = cov[0] ** 0.5
        stated = np.sqrt(np.nanmean([np.nanmean(s[1:] ** 2) for _, _, s in group]))
        link = cov / cov[0]
        wide = spread(kept, lambda c: (lambda v: v[1] / v[0])(links(c)), rng)
        curved = covariance([products(less_curve(e, 2)) for e in kept])
        text += f" {np.sqrt(np.mean(np.square(offsets))):7.3f} {size:7.4f} {stated:7.4f}"
        text += "".join(f" {link[k]:5.2f}" for k in SHOWN)
        text += f" {wide:5.2f} {curved[1] / curved[0]:5.2f}"
    else:
        text += " " * 73
        if not known:
            places = [p[1:] for p, _, _ in group]
        if not places:
            return text
    for order in (3, 4, 5):
        link, size = from_differences(places, order)
        text += f" {link:5.2f}"
    return text + f" {size:7.4f}"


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
    print(f"{'':86}  clips lost offset    size  stated", end="")
    print("".join(f" {'+' + str(k):>5}" for k in SHOWN), "    ±   fit    d3    d4    d5  d-size")
    for case, group in groups.items():
        for i, axis in enumerate("xy"):
            print(line(case, axis, [(g[:, i], g[:, 2 + i], g[:, 4 + i]) for g in group]))


main()
