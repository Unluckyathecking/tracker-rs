"""What the errors of each made-up case go with.

  clips    how many
  click    how far off the clicks were, and `share`: how much of that miss is carried round
           with the ball (1 if tracking holds on to the spot that was clicked, 0 if it finds
           the same middle whatever the click), with its uncertainty. `rest` is the turning
           part that the click does not explain, in px a direction. Without spin the miss
           and a steady offset cannot be told apart, so these are left out.
  steady   how much of the click's miss a steady offset gives back (-1 if tracking goes to
           the true middle). `rest` is the steady offset that the click does not explain.
  after    size of the error, the click's own miss taken off, 1-3, 4-10, 11-30, 31-60 and
           61+ frames after the click. It climbs if tracking drifts.
  along    mean error along the motion and across it, and their scatter
  phase    share of the error's variance that goes with where the middle lies between two
           pixels
"""

import re
import sys
from collections import defaultdict

import numpy as np

import links

AGES = ((1, 4), (4, 11), (11, 31), (31, 61), (61, 1000))


def share(found, miss):
    """Multiple of `miss` in `found`, its uncertainty, and what is left."""
    f, m = np.ravel(found), np.ravel(miss)
    if (m**2).sum() == 0:
        return np.nan, np.nan, np.sqrt((f**2).mean())
    k = (f * m).sum() / (m**2).sum()
    left = f - k * m
    return k, np.sqrt((left**2).sum() / (len(f) - 1) / (m**2).sum()), np.sqrt((left**2).mean())


def cause(name, group):
    spin = float(re.search(r"spin=([\d.]+)", name)[1])
    misses, steady, turned, ways, phases = [], [], [], [], []
    ages = [[] for _ in AGES]
    used = 0
    for full in group:
        error = full[:, :2] - full[:, 2:4]
        if np.nanmax(np.abs(error - np.nanmedian(error, axis=0))) > links.LOST:
            continue
        used += 1
        e, truth = (error - error[0])[1:], full[1:, 2:4]
        ok = ~np.isnan(e[:, 0])
        n = len(e)
        design = links.both(np.ones((n, 1)))
        if spin:
            design = np.hstack([design, links.turning(n, spin)])
        both = np.concatenate([ok, ok])
        mix = np.linalg.pinv(design[both]) @ e.T.ravel()[both]
        misses.append(error[0])
        steady.append(mix[:2])
        turned.append(mix[2:] if spin else (np.nan, np.nan))
        for (a, b), out in zip(AGES, ages):
            out.extend(e[a - 1 : b - 1][ok[a - 1 : b - 1]].ravel())
        step = full[1:, 2:4] - full[:-1, 2:4]
        way = step / np.hypot(*step.T)[:, None]
        ways.append(np.column_stack([(e * way).sum(1), e[:, 1] * way[:, 0] - e[:, 0] * way[:, 1]])[ok])
        for axis in (0, 1):
            t = 2 * np.pi * truth[ok, axis]
            v = e[ok, axis] - e[ok, axis].mean()
            x = np.column_stack([np.sin(t), np.cos(t), np.sin(2 * t), np.cos(2 * t)])
            phases.append((v, x, axis))
    ways = np.concatenate(ways)
    explained = total = 0.0
    for axis in (0, 1):
        v = np.concatenate([v for v, _, a in phases if a == axis])
        x = np.concatenate([x for _, x, a in phases if a == axis])
        x = x - x.mean(0)
        explained += ((x @ (np.linalg.pinv(x) @ v)) ** 2).sum()
        total += (v**2).sum()
    size = lambda v: np.sqrt(np.mean(np.square(v))) if len(v) else np.nan
    line = f"{name:92}{used:3} | {np.hypot(*np.array(misses).T).mean():5.2f}"
    line += " {:6.3f} {:5.3f} {:6.4f} |".format(*share(turned, misses))
    line += " {:6.3f} {:5.3f} {:6.4f} |".format(*share(steady, misses))
    line += "".join(f" {size(a):6.4f}" for a in ages) + " |"
    line += "".join(f" {v:7.4f}" for v in (*ways.mean(0), *ways.std(0)))
    return line + f" | {explained / total:4.2f}"


print(
    f"{'':92}clips| click  share   +-    rest | steady   +-    rest |"
    "    1-3   4-10  11-30  31-60    61+ |   along  across  scatter of both | phase"
)
groups = defaultdict(list)
for (case, _), full in links.clips(sys.argv[1]).items():
    groups[case].append(full)
for case, group in groups.items():
    print(cause(case, group))
