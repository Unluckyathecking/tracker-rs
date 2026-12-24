"""Which wrong places the program warns of, without a change to it (A) and with it (B).

`warned.py <results of A> <results of B> <notes>`, after `score.py table` for each.

wrong: a place that the program keeps, after the one clicked, in a picture where the
object's middle is known, further from it than LIMIT in `score.py`. good: the same, within it.
listed: in the program's own list of places to check.
sentence: in or after the frame named by "From frame N the circle may have slid along the
object". No other sentence says which places are wrong, so no other one counts.
in doubt: a good place that the sentence covers on B and that is not listed on A.
"""
import math
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import score  # noqa: E402

NAMED = re.compile(r"^Warning: From frame (\d+) the circle may have slid along the object\.", re.M)
OTHERS = {"stopped": r"^Stopped at frame \d+", "check the last places": r"^Check the last ", "taken back": r"^The object was lost straight",
          "hardly moved": r"^Warning: This object hardly moved", "not found in the last frames": r"^Note: The object was not found in the last"}
STEADY = ("A camera drops", "A phone drops", "B swings", "E ball and hook")
NO_DOUBT = ("A phone drops", "B swings")


class Trial:
    def __init__(self, name, results, notes):
        self.name, self.group = name, score.of(score.GROUPS, name)
        steps = score.rows(results / f"{name}.csv")
        self.kept = {int(r["frame"]): (float(r["x"]), float(r["y"])) for r in steps if r["x"] and not r["missed"]}
        self.taken = sum(r["missed"] == "TakenBack" for r in steps)
        self.listed = {int(r["frame"]) for r in steps if r["to_check"] == "1"}
        self.first_known = next((int(r["frame"]) for r in steps if r["may_have_slid"] == "1"), None)
        known, clicked = score.places(score.clip(name), notes), int(steps[0]["frame"])
        off = {f: math.dist(at, known[f]) for f, at in self.kept.items() if f in known and f != clicked}
        limit = score.of(score.LIMIT, name)
        self.wrong = {f: d for f, d in off.items() if d > limit}
        self.good = off.keys() - self.wrong.keys()
        self.said = (results / f"{name}-said.txt").read_text()
        named = NAMED.findall(self.said)
        if len(named) != (self.first_known is not None):
            sys.exit(f"{name}: the sentence is said {len(named)} times, but the program knew of it first in frame {self.first_known}")
        self.named = int(named[0]) if named else None
        self.unwarned = {f: d for f, d in self.wrong.items() if f not in self.listed and not self.covers(f)}

    def covers(self, frame):
        return self.named is not None and frame >= self.named

    def count(self, frames):
        return f"{len(frames)} ({len(self.listed & set(frames))} listed, {sum(map(self.covers, frames))} by the sentence)"

    def others(self):
        return ", ".join(name for name, words in OTHERS.items() if re.search(words, self.said, re.M)) or "nothing"


def read(results, notes):
    """Every trial that followed anything, with the outlines that were chosen after a question."""
    names = [t + more for t in score.trials("free") for more in ("", *(f"-{rule}" for rule in score.RULES))]
    return {n: Trial(n, results, notes) for n in names if (results / f"{n}.csv").exists()}


def tracks(results, name):
    """What was found, without what is said about it."""
    return [{k: v for k, v in r.items() if k != "may_have_slid"} for r in score.rows(results / f"{name}.csv")]


def show(which, trials):
    print(f"\nWrong and good places, and what {which} says about them. 'Unwarned' is neither listed nor covered by the sentence.")
    for t in trials.values():
        slid = "no sentence" if t.named is None else f"sentence from {t.named}, known at {t.first_known}, on {sum(map(t.covers, t.kept))} of {len(t.kept)} places"
        print(f"{which} {t.name:30} wrong {t.count(t.wrong)}, unwarned {len(t.unwarned)}; good {t.count(t.good)}; {slid}; took back {t.taken}; also says: {t.others()}")
    for t in trials.values():
        if t.unwarned:
            print(f"{which} UNWARNED {t.name}: " + ", ".join(f"frame {f} {d:.0f} px" for f, d in sorted(t.unwarned.items())))


def warnings(a, b):
    print("\nPart 1. Trials and places wrong without a warning, A then B")
    counts = lambda ts, group: [(len(t.unwarned) > 0, len(t.unwarned)) for t in ts.values() if group in (t.group, "all")]
    for group in (*dict.fromkeys(score.GROUPS.values()), "all"):
        (ta, pa), (tb, pb) = ([sum(c) for c in zip(*counts(ts, group))] or [0, 0] for ts in (a, b))
        print(f"{group:18} trials {ta} then {tb}, places {pa} then {pb}")
    new = [n for n, t in b.items() if t.unwarned and not (n in a and a[n].unwarned)]
    print("new ones: " + (", ".join(new) or "none"))
    if pa == 0:
        print("A has none, so the change is not needed")
    return tb < ta and pb < pa and not new


def work(results):
    """Followed to the end, clicks, clicks when giving up and sets of clicks with a wrong place, by set-up."""
    done = {group: [0, 0.0, 0.0, 0] for group in dict.fromkeys(score.GROUPS.values())}
    for name in score.clips("free"):
        path = results / f"{name}-student.csv"
        if path.exists():
            tries, row = score.rows(path), done[score.of(score.GROUPS, name)]
            row[1] += score.median(int(t["total"]) for t in tries)
            row[2] += score.median(int(t["gives_up"]) for t in tries)
            row[3] += sum(float(t["worst"]) > score.of(score.LIMIT, name) for t in tries)
    return done


def steady(a, b, folders, notes):
    print("\nA click that led nowhere now counts as nothing found, which can raise the clicks. Compare A with B only, not with older tables.")
    print("Part 2. Trials followed to the end, student clicks, clicks when giving up, sets of clicks with a wrong place, A then B")
    then, now = map(work, folders)
    for done, folder, trials in ((then, folders[0], a), (now, folders[1], b)):
        for t in trials.values():
            done[t.group][0] += score.judge(t.name, folder, notes)[0] == "followed"
    for group in then:
        print(f"{group:18} " + ", ".join(f"{x:g} then {y:g}" for x, y in zip(then[group], now[group])))
    return all(now[g][0] >= then[g][0] and now[g][1] <= then[g][1] and now[g][2] <= then[g][2] for g in STEADY)


def good_places(a, b):
    print("\nPart 3. Good places lost, and good places put in doubt, by trial")
    none = lambda n, ts: ts[n].good if n in ts else set()
    lost = {n: none(n, a) - none(n, b) for n in a}
    print("lost: " + (", ".join(f"{n} {len(f)}" for n, f in lost.items() if f) or "none in any trial"))
    doubted = {}
    for n, t in b.items():
        doubted[n] = {f for f in t.good if t.covers(f)} - (a[n].listed if n in a else set())
        if t.named is not None:
            print(f"{n:30} in doubt {len(doubted[n])} of {len(t.good)} good, beside {sum(map(t.covers, t.wrong))} of {len(t.wrong)} wrong")
    for group in dict.fromkeys(score.GROUPS.values()):
        those = [n for n, t in b.items() if t.group == group]
        print(f"{group:18} {sum(b[n].named is not None for n in those)} of {len(those)} trials have the sentence, {sum(len(doubted[n]) for n in those)} good places in doubt")
    return not any(lost.values()) and not any(f for n, f in doubted.items() if b[n].group in NO_DOUBT)


def blocks(b):
    """A sentence that shows on nearly every block tells little, so good and wrong films are kept apart."""
    print("\nSliding blocks on B, by circle: films with a wrong place, then films without one")
    for way in ("", "-sized", *score.DRAWN, "-chosen", "-close"):
        those = [t for t in b.values() if t.group == "B sliding block" and t.name == score.clip(t.name) + way]
        for kind, films in (("wrong", [t for t in those if t.wrong]), ("good", [t for t in those if not t.wrong])):
            told = [t for t in films if t.named is not None]
            more = sum(sum(map(t.covers, t.good)) > sum(map(t.covers, t.wrong)) for t in told)
            print(f"{way.strip('-') or 'guessed':14} {kind:5} films {len(films)}: the sentence shows in {len(told)}, and covers more good places than wrong ones in {more}")


def main():
    folders, notes = [Path(p) for p in sys.argv[1:3]], Path(sys.argv[3])
    a, b = (read(folder, notes) for folder in folders)
    show("A", a)
    show("B", b)
    differ = [n for n in a.keys() | b.keys() if n not in a or n not in b or tracks(folders[0], n) != tracks(folders[1], n)]
    print(f"\nTrials where A and B did not find the same places or list the same ones: {', '.join(sorted(differ)) or 'none'}")
    parts = [warnings(a, b), steady(a, b, folders, notes), good_places(a, b)]
    blocks(b)
    print("\n" + ", ".join(f"part {n} {'holds' if holds else 'FAILS'}" for n, holds in enumerate(parts, 1)))


if __name__ == "__main__":
    main()
