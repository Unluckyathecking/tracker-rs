"""Take one rule out at a time, and see that a test notices."""
import subprocess, sys

UI, MODEL = "crates/app/src/ui/", "crates/app/src/model/"
BAR, LOOK, SESSION = UI + "to_check.rs", MODEL + "session/to_check.rs", MODEL + "session.rs"
CORE = "crates/core/src/"
SHEET, TABLE, DOUBT = CORE + "export/workbook/chart.rs", CORE + "table/mod.rs", CORE + "project/to_check.rs"
DRAWN, WORKED = CORE + "export/graph/mod.rs", CORE + "analysis/"
UNIT = ["-p", "tracker-app", "--lib", "to_check"]
FLOW = ["-p", "tracker-app", "--test", "flow", "to_check"]
CLI = ["-p", "tracker-cli", "places"]
OUT = ["-p", "tracker-core", "--test", "export_results"]
RULE = ["-p", "tracker-core", "--test", "to_check"]
FILE = ["-p", "tracker-core", "--test", "project"]
EACH, CLICK, HAND = "each_place_can_be_kept", "one_click_keeps_moves", "a_long_run_in_doubt"
NEXT, PICTURE, HARD = "going_on_without_an_answer", "nobody_can_judge", "hard_to_follow"
WARNED = "places_to_check_are_warned_of"
CASES = [
    ("this warning first", SESSION, ".chain(unchecked)\n            .chain(self.doubts(true))", ".chain(self.doubts(true))\n            .chain(unchecked)", UNIT, "told_before_a_curve"),
    ("next goes on", LOOK, "**next > frame", "**next >= frame", UNIT, NEXT),
    ("wait for the picture", BAR, "has_picture && places", "{ let _ = has_picture; true } && places", UNIT, PICTURE),
    ("confirm only a place to check", LOOK, "self.is_settled() && self.to_check().contains(&frame)", "self.to_check().contains(&frame)", UNIT, "nothing_is_confirmed"),
    ("this is right", BAR, "session.confirm();", "", FLOW, CLICK),
    ("by hand, button", BAR, "session.mark_to_check();", "", FLOW, "the_keyboard_is_enough"),
    ("by hand, from here", LOOK, "wrong.retain(|frame| *frame >= self.frame);", "", UNIT, HAND),
    ("by hand, goes there", LOOK, "self.show(wrong[0]);", "", UNIT, HAND),
    ("by hand, tool", LOOK, "self.click_again(Tool::Mark);", "", UNIT, HAND),
    ("why, in the bar", LOOK, "if self.object().hard_to_follow {", "if false {", UNIT, HARD),
    ("long list in a menu", BAR, "if places.len() as f32 * PLACE < ui.available_width() - CONTROLS {", "if true {", UNIT, "a_long_list_scrolls"),
    ("sheet, under the values", SHEET, "write_line(sheet, row, &warning)?;", "let _ = (row, &warning);", OUT, WARNED),
    ("command line, under the values", "crates/cli/src/report.rs", 'text += &format!("Warning: {warning}\\n");', 'let _ = warning;', CLI, "places_near_a_loss"),
    ("why, with a curve", WORKED + "mod.rs", "not_checked(&places, count, self.hard_to_follow)", "not_checked(&places, count, false)", RULE, HARD),
    ("why, on a graph", DRAWN, "let hard = table.is_hard_to_follow();", "let hard = false;", OUT, HARD),
    ("why, in a table", WORKED + "table.rs", "table.with_hard_to_follow(self.hard_to_follow)", "table.with_hard_to_follow(false)", RULE, HARD),
    ("why, beside a table", WORKED + "show.rs", "about_to_check(self.hard_to_follow)", "about_to_check(false)", RULE, HARD),
    ("older files", CORE + "project/mod.rs", "    #[serde(default)]\n    pub hard_to_follow", "    pub hard_to_follow", FILE, "without_the_optional_parts"),
]


def test(where):
    run = subprocess.run(["cargo", "test", "--locked", *where], capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


bad = 0
for where in (UNIT, FLOW, CLI, OUT, RULE, FILE):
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
    noticed = any(wanted in f for f in failed)
    bad += not noticed
    print(f"{'noticed' if noticed else 'MISSED'}: {name}: {failed}", flush=True)
    if not noticed:
        print(said[-2500:], flush=True)
sys.exit(bad != 0)
