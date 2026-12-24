"""Break the code in one place after another and see which tests notice."""
import subprocess, sys

APP = "crates/app/src/"
UNIT, WINDOW = ["-p", "tracker-app", "--lib"], ["-p", "tracker-app", "--test", "objects"]
CORE = ["-p", "tracker-core", "--test", "project_zero"]
# File, code, what takes its place, where the tests are, one that has to fail.
BREAKS = [
    ("crates/core/src/analysis/notes.rs", "let time = project.time_origin.is_none() && start != frame;",
     "let time = project.time_origin.is_none() && !object.marks.contains_key(&frame);",
     CORE, "a_table_that_starts_before_zero_says_what_its_times_count_from"),
    ("crates/core/src/project/mod.rs", "        self.objects.iter().find_map(|object| {",
     "        self.objects.iter().rev().find_map(|object| {",
     CORE, "nothing_done_to_a_second_object_changes_the_first"),
    (APP + "ui/results.rs", "    let room = room + names;\n", "    let room = room + 0.0 * names;\n",
     WINDOW, "a_second_object_leaves_the_explanations_open"),
    (APP + "model/session/table.rs", "if !self.has_several() || all.is_empty() {", "if all.len() < 2 {",
     UNIT, "an_object_alone_with_points_has_its_name_in_the_table"),
    (APP + "ui/results.rs", "let above = ui.cursor().top() - top + names;", "let above = ui.cursor().top() - top + 0.0 * names;",
     WINDOW, "a_second_object_takes_two_clicks"),
    (APP + "model/session/worked.rs", "        if now.moved_since(&last.basis).is_some() {", "        if false {",
     UNIT, "a_first_or_earlier_point_of_the_first_object_moves_the_second"),
    (APP + "model/session/worked.rs", "let goes_on = last.step == self.history.step() || !is_seen;", "let goes_on = true || !is_seen;",
     UNIT, "it_is_said_until_the_next_change"),
    (APP + "model/session/worked.rs", "let goes_on = last.step == self.history.step() || !is_seen;", "let goes_on = !is_seen;",
     UNIT, "what_a_run_did_is_told_after_its_end"),
    (APP + "model/session/worked.rs", "let goes_on = last.step == self.history.step() || !is_seen;", "let goes_on = last.step == self.history.step();",
     UNIT, "starting_the_first_object_again_moves_the_zero_away_and_back"),
    (APP + "model/session/worked.rs", "        now.moved_since(before)?;\n", "",
     UNIT, "nothing_is_told_that_is_no_longer_so"),
    (APP + "model/session/worked.rs", "let is_seen = self.is_settled() && self.aim()", "let is_seen = self.aim()",
     UNIT, "what_a_run_did_is_told_after_its_end"),
    (APP + "model/session/worked.rs", "before.clone().renamed(now)", "before.clone()",
     UNIT, "what_is_told_keeps_up_with_the_objects"),
    (APP + "model/history.rs", "            step: revision,\n", "            step: 0,\n",
     UNIT, "what_is_added_belongs_to_the_same_step"),
    (APP + "model/session/zero.rs", "                && !(is_same && number == new.number)\n", "",
     UNIT, "one_object_is_never_told_where_it_is_measured_from"),
    (APP + "model/session/zero.rs", "time: project.time_origin.is_none().then_some(zero.time),", "time: Some(zero.time),",
     UNIT, "a_moment_that_the_student_chose_as_zero_is_moved_by_no_object"),
    (APP + "model/session/zero.rs", "place: project.calibration.origin.is_none().then_some(zero.place),", "place: Some(zero.place),",
     UNIT, "a_zero_that_the_student_placed_is_moved_by_no_object"),
    (APP + "model/session.rs", "            .chain(self.worked.moved())\n", "",
     WINDOW, "objects_are_chosen_named_hidden_and_removed"),
    (APP + "ui/prompt.rs", "    if title == HAS_POINT {", "    if title.is_empty() {",
     UNIT, "what_is_said_names_the_object_if_there_are_several"),
    (APP + "ui/prompt.rs", "    (named(session, &title), hint)", "    (title, hint)",
     UNIT, "the_strip_says_which_object_is_tracked_or_marked"),
    (APP + "ui/prompt.rs", 'format!("Delete the point {whose}in this frame.")', '"Delete the point in this frame."',
     WINDOW, "a_click_on_the_graph_chooses_the_object_there"),
    (APP + "ui/prompt.rs", 'format!("Put the point {whose}in this frame yourself.")', '"Put the point in this frame yourself."',
     WINDOW, "a_click_on_the_graph_chooses_the_object_there"),
    (APP + "model/session/following.rs", "            self.worked.before.clone_from(&following.basis);\n", "",
     UNIT, "a_click_that_led_nowhere_changes_nothing_that_is_told"),
    (APP + "model/session/objects.rs", "            each.extend(doubts.map(|doubt| format!(\"{name}: {doubt}\")));\n", "            drop(doubts);\n",
     UNIT, "another_object_that_hardly_moved_is_a_warning_with_its_name"),
    (APP + "model/session/objects.rs", "        self.put_away();\n        self.put_down();\n", "        self.put_away();\n        self.tool = None;\n",
     UNIT, "a_question_about_one_object_goes_when_another_is_turned_to"),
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

for where in (UNIT, WINDOW, CORE):
    run, failed, built = test(where)
    say(f"whole {where[-1]}: built {built}, failed {failed}")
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
