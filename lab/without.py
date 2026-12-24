"""Take one rule out at a time, and see that a test notices."""
import subprocess, sys

UI, LOOK = "crates/app/src/ui/", "crates/app/src/model/session/to_check.rs"
TRACK = "crates/cli/src/track.rs"
FLOW = ["-p", "tracker-app", "--test", "flow", "--", "what_helps", "places_outside"]
CLI = ["-p", "tracker-cli", "--test", "command", "--", "blurred", "lost"]
BLUR = "    if let Some(words) = blur {\n        note(words);\n    }\n"
OTHERS = "    tell_of_others(project, ask.map_or(0, |ask| ask.frames.len()));\n"
CASES = [
    ("the places before the blur", UI + "prompt.rs", "blur.filter(|_| session.to_check().is_empty())", "blur.filter(|_| true)", FLOW, "comes_after_the_places"),
    ("a lost click before the places", LOOK, " && !self.was_lost_at_once()", "", FLOW, "comes_last_after_a_click"),
    ("only the part in use", "crates/core/src/project/to_check.rs", "self.range.is_none_or(|range| range.uses(frame)) && ", "", FLOW, "places_outside_the_part"),
    ("the blur straight after the places", TRACK, BLUR + OTHERS, OTHERS + BLUR, CLI, "what_helps_against_a_blur_is_said_once"),
    ("asked at the end of the clip too", TRACK, "lost.and_then(|_| ", "lost.filter(|_| run.gave_up()).and_then(|_| ", CLI, "a_ball_lost_just_before_the_end"),
]


def test(where):
    # A test that waits for ever is told by its name, as only the others end in a line.
    run = subprocess.run(["timeout", "400", "cargo", "test", "--locked", *where], capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


bad = 0
for where in (FLOW, CLI):
    code, said = test(where)
    print("whole", where[1:], "passes" if code == 0 else "FAILS\n" + said[-3000:], flush=True)
    bad += code != 0
for name, path, old, new, where, wanted in CASES:
    whole = open(path).read()
    if whole.count(old) != 1:
        print(f"NOT FOUND ONCE: {name}", flush=True)
        bad += 1
        continue
    open(path, "w").write(whole.replace(old, new))
    code, said = test(where)
    open(path, "w").write(whole)
    failed = sorted({l.split()[1] for l in said.splitlines() if l.startswith("test ") and l.endswith("FAILED")})
    failed += ["for ever: " + l.split()[1] for l in said.splitlines() if "has been running for over" in l] if code == 124 else []
    noticed = any(wanted in f for f in failed)
    bad += not noticed
    print(f"{'noticed' if noticed else 'MISSED'}: {name}: {failed}", flush=True)
    if not noticed:
        print(said[-2500:], flush=True)
sys.exit(bad != 0)
