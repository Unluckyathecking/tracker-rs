#!/usr/bin/env bash
# try.sh PROGRAM: the scripts for the held-back films, tried on a made-up film with a known answer.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); work=$(mktemp -d)
cp "$here"/*.py "$here"/count.sh "$work"
mkdir "$work/clips"
# A dark square, 80 across, middle (200, 140), and a dark bar, 160 by 40, middle (440, 240).
ffmpeg -v error -f lavfi -i color=white:s=640x360:r=30:d=0.5 \
  -vf "drawbox=160:100:80:80:black:fill,drawbox=360:220:160:40:black:fill" -pix_fmt yuv420p "$work/clips/made.mp4"
cp "$work/clips/made.mp4" "$work/clips/bar.mp4"
cat > "$work/second.json" <<'J'
[{"name": "made", "line": "compact", "object": "square ball", "place": "made up", "frames": {"3": [[160, 100], [240, 100], [240, 180], [160, 180]]}},
 {"name": "bar", "line": "longer", "object": "bar", "place": "made up", "frames": {"5": [[360, 220], [520, 220], [520, 260], [360, 260]]}}]
J
echo '{"made": "no", "bar": "places"}' > "$work/second-public.json"
echo 'Statement: "a made-up statement"' > "$work/second-statement.txt"
bash "$work/count.sh" second "$work/clips" "$work/real" "$1" made-up
/usr/bin/python3 - "$work" <<'P'
import contextlib, io, json, sys
from pathlib import Path
import numpy as np
work = Path(sys.argv[1]); sys.path.insert(0, str(work))
import count
truth = json.loads((work / "real/truth.json").read_text())
assert len(truth) == 26, len(truth)
square, bar = truth[0], truth[13]
assert np.allclose([square["x"], square["y"], square["radius"]], [199.5, 139.5, 80 / np.pi**0.5], atol=0.6), square
assert np.allclose([bar["x"], bar["y"]], [439.5, 239.5], atol=0.6) and bar["long"], bar
right = [t["click"] for t in truth[:13] if t["way"] == "right"]
assert np.allclose(right, [[231.5, 139.5], [251.5, 139.5]], atol=1.5), right
notes = work / "real"
for t, answer, want in (
    (square, "Placed 200,140,45", "right"), (square, "Placed 230,140,45", "rough"), (square, "Placed 200,140,90", "rough"),
    (square, "Placed 245,140,45", "WRONG"), (bar, "Placed 510,240,300", "right"), (bar, "Placed 440,265,20", "WRONG"),
):
    got = count.judge(t, answer, notes)[0]
    assert got == want, (answer, got, want)
offer = "x: {}, y: {} }}, radius: {}"
first, second = offer.format(200, 140, 45), offer.format(300, 200, 45)
for answer, want in (
    (f"Far({first})", ("far", "first")), (f"Unclear([{first}, {second}])", ("picks", "first")),
    (f"Unclear([{second}, {first}])", ("picks", "later")), (f"Unclear([{second}])", ("picks", "drawn")), ("Nothing", ("none", "drawn")),
):
    assert count.judge(square, answer, notes)[:2] == want, (answer, want)
close, far = [200, 140, 45], [300, 200, 45]
base = {"kind": "middle", "offered": [close, [220, 140, 45]], "cost": "later", "click": [210, 140]}
for t, want in (
    (base, [1, 1, 1, 1, 0, 0]), (base | {"cost": "first"}, [1, 1, 1, 0, 0, 0]), (base | {"offered": [close, far]}, [1, 1, 0, 0, 1, 1]),
    (base | {"offered": [close]}, [1, 0, 0, 0, 0, 0]), (base | {"offered": []}, [0] * 6),
):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        count.several("x", [t])
    assert [int(n) for n in out.getvalue().splitlines()[0].split()[2:]] == want, (t, out.getvalue())
for circle, want in (((200, 140, 45), "right"), ((230, 140, 45), "rough"), ((245, 140, 45), "WRONG")):
    assert count.grade(square, count.pixels(square, notes), *circle) == want, circle
one = {"film": "a", "setup": "s", "kind": "off", "cost": None, "yes": None}
told = [one | {"got": "WRONG"}, one | {"got": "none", "cost": "drawn"}, one | {"got": "right"}]
told += [one | {"got": "picks", "cost": cost, "yes": yes} for cost, yes in (("first", "right"), ("later", "WRONG"), ("drawn", "WRONG"), ("drawn", "rough"))]
out = io.StringIO()
with contextlib.redirect_stdout(out):
    count.hurried("x", told)
said = out.getvalue().splitlines()
assert said[0] == "x: 1 films, 1 set-up(s)" and [int(n) for n in said[1].split()[2:]] == [7, 4, 2, 1, 1, 2, 1, 3, 1], said
part = {"long": False, "kind": "middle"}
told = [part | {"film": "a", "known": "name", "got": "right"}] * 3 + [part | {"film": "b", "known": "no", "got": g} for g in ("WRONG", "right")]
out = io.StringIO()
with contextlib.redirect_stdout(out):
    count.leak(told)
said = [row.split() for row in out.getvalue().splitlines()[3:6]]
assert out.getvalue().splitlines()[1] == 'Statement: "a made-up statement"', out.getvalue()
assert [" ".join(row[-9:]) for row in said] == ["4 of 5 1 of 2 1 of 2", "1 of 5 1 of 2 1 of 2", "0 of 5 0 of 2 0 of 5"], said
print("the scripts agree with the made-up film")
P
