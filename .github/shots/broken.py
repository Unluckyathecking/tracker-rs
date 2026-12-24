"""Break the code in one place after another and see which tests notice."""
import subprocess, sys

APP = "crates/app/src/"
UNIT, WINDOW = ["-p", "tracker-app", "--lib", "collision", "--", "--skip", "count_them_all"], ["-p", "tracker-app", "--test", "collision"]
# File, code, what takes its place, where the tests are, one that has to fail.
BREAKS = [
    (APP + "tools/collision/reading.rs", "position: position * metres,", "position,",
     UNIT, "the_unit_of_length_changes_nothing"),
    (APP + "tools/collision/reading.rs", "xx: cov.xx * square,", "xx: cov.xx,",
     UNIT, "the_unit_of_length_changes_nothing"),
    (APP + "tools/collision/reading.rs", "    seen.iter().flatten().any(|one| one.run.is_some())", "    seen.iter().flatten().all(|one| one.run.is_some())",
     UNIT, "only_places_put_by_hand_have_an_uncertainty"),
    (APP + "tools/collision/reading.rs", "clear.map_or([false; 2], |clear| sides.reach_into(clear))", "clear.map_or([false; 2], |_| [false; 2])",
     UNIT, "frames_that_reach_into_the_knock_are_warned_of"),
    (APP + "tools/collision/reading.rs", "    if clear.is_none() {", "    if false {",
     UNIT, "without_a_collision_the_frame_can_be_said"),
    (APP + "tools/collision/reading.rs", "    let sides = chosen.map_or(clear.clone(), Ok);", "    let sides = clear.clone();",
     UNIT, "frames_found_leave_the_contact_out_and_can_be_changed"),
    (APP + "tools/collision/reading.rs", "            if clicks.len() > 1 {", "            if clicks.len() > 9 {",
     UNIT, "places_that_may_be_wrong_are_pointed_out"),
    (APP + "tools/collision/model.rs", "let (before, after) = (before.split_last()?.1, after.split_first()?.1);", "",
     UNIT, "a_contact_leaves_its_own_frame_and_the_next_ones_out"),
    (APP + "tools/collision/model.rs", "            Some(pair) => Some((pair, self.sides)),", "            Some(pair) => Some((pair, None)),",
     UNIT, "an_object_that_is_gone_takes_its_frames_with_it"),
    (APP + "tools/collision/model.rs", "                    && sides.after.to <= session.clip.last()\n", "",
     UNIT, "a_choice_that_makes_no_sense_is_not_used_and_not_written_over"),
    (APP + "tools/collision/panel.rs", "        told_without\n", "        told\n",
     WINDOW, "momentum_before_and_after_is_measured"),
    (APP + "tools/collision/panel.rs", "    for why in &reading.warnings {", "    for why in reading.warnings.iter().skip(9) {",
     WINDOW, "a_collision_is_saved_and_opened_again"),
    (APP + "tools/collision/mod.rs", "        if are_read {", "        if are_read || true {",
     WINDOW, "a_mass_that_is_not_clear_is_asked_for_again"),
    (APP + "tools/collision/mod.rs", "            edit.request_focus();\n", "",
     WINDOW, "momentum_before_and_after_is_measured"),
]

out = open("shots/broken.txt", "w")
def say(text):
    print(text, flush=True)
    out.write(text + "\n")
    out.flush()

def test(where):
    run = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", *where],
                         capture_output=True, text=True)
    failed = sorted({l.split()[1] for l in run.stdout.splitlines() if l.startswith("test ") and l.endswith("FAILED")})
    built = "test result:" in run.stdout
    return run, failed, built

for where in (UNIT, WINDOW):
    run, failed, built = test(where)
    say(f"whole {where[3]}: built {built}, failed {failed}")
    for line in run.stdout.splitlines():
        if "panicked at" in line or line.startswith("graph of"):
            say("    " + line)
missed = 0
for path, code, instead, where, name in BREAKS:
    text = open(path).read()
    if text.count(code) != 1:
        say(f"NOT TRIED {path}: found {text.count(code)} times: {code[:60]!r}")
        continue
    open(path, "w").write(text.replace(code, instead))
    run, failed, built = test(where)
    open(path, "w").write(text)
    if not built:
        errors = [l for l in run.stderr.splitlines() if l.startswith("error")]
        say(f"NOT BUILT {path}: {errors[:3]}")
        continue
    noticed = any(one.endswith(name) for one in failed)
    missed += not noticed
    say(f"{'noticed' if noticed else 'MISSED'}: {code.strip()[:70]!r} -> {failed}")
sys.exit(min(missed, 1))
