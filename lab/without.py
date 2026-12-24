"""Take one rule out at a time, and see that a test notices."""
import subprocess, sys

UI, MODEL = "crates/app/src/ui/", "crates/app/src/model/"
BAR, LOOK, SESSION = UI + "to_check.rs", MODEL + "session/to_check.rs", MODEL + "session.rs"
CORE = "crates/core/src/"
SHEET, TABLE, DOUBT = CORE + "export/workbook/chart.rs", CORE + "table/mod.rs", CORE + "project/to_check.rs"
DRAWN, WORKED = CORE + "export/graph/mod.rs", CORE + "analysis/"
UNIT = ["-p", "tracker-app", "--lib", "to_check"]
FLOW = ["-p", "tracker-app", "--test", "flow", "to_check", "--", "--skip", "draw"]
CLI = ["-p", "tracker-cli", "places"]
OUT = ["-p", "tracker-core", "--test", "export_results"]
FAST = ["-p", "tracker-core", "--test", "fast"]
PAPER = ["-p", "tracker-core", "--test", "export_xlsx"]
RULE = ["-p", "tracker-core", "--test", "to_check"]
FILE = ["-p", "tracker-core", "--test", "project"]
EACH, CLICK, HAND = "each_place_can_be_kept", "one_click_keeps_moves", "a_long_run_in_doubt"
NEXT, PICTURE, HARD = "going_on_without_an_answer", "nobody_can_judge", "hard_to_follow"
CALM, TWICE = "a_fast_object_gets_advice", "a_double_click_or_a_held_key"
HEAD = ["-p", "tracker-app", "--lib", "remarks"]
BLANK = "a_place_without_a_picture"
WARNED = "places_to_check_are_warned_of"
CASES = [
    ("a look first", UI + "screen.rs", "i.time - self.since >= A_LOOK && ", "", FLOW, TWICE),
    ("held key", UI + "screen.rs", " && !i.events.iter().any(is_held)", " && { let _ = is_held; true }", FLOW, TWICE),
    ("buttons wait", BAR, "button.clicked() && is_meant", "{ let _ = is_meant; button.clicked() }", FLOW, TWICE),
    ("video waits", UI + "video.rs", "if !is_early {", "if { let _ = is_early; true } {", FLOW, TWICE),
    ("row goes on below", BAR, "ui.horizontal_wrapped(|ui| {", "ui.horizontal(|ui| {", FLOW, CLICK),
    ("calm for speed", DOUBT, "self == Self::Fast\n", "false\n", UNIT, CALM),
    ("loss leads", DOUBT, "(true, true) => Reason::LostAndFast,", "(true, true) => Reason::Fast,", UNIT, CALM),
    ("advice in remarks", SESSION, "warnings.chain(self.advice())", "warnings", UNIT, CALM),
    ("advice in sight, short", UI + "remarks.rs", "Some(other) if is_short(ui) => (both(ui, &first.text, other, &more), None),", "Some(_) if is_short(ui) => (beginning(ui, &first.text, &more), None),", HEAD, "advice_is_told"),
    ("advice in sight", UI + "remarks.rs", "if let Some(advice) = &self.advice {", "if let Some(advice) = self.advice.as_ref().filter(|_| false) {", HEAD, "advice_is_told"),
    ("few at once", DOUBT, "to_check.take(BEFORE_A_MISS).collect();", "to_check.collect();", RULE, "no_more_than_the_last_few"),
    ("this warning first", SESSION, ".chain(unchecked)\n            .chain(self.doubts(true))", ".chain(self.doubts(true))\n            .chain(unchecked)", UNIT, "told_before_a_curve"),
    ("next goes on", LOOK, "**next > frame", "**next >= frame", UNIT, NEXT),
    ("wait for the picture", BAR, " && !(is_here && screen.is_blank())", "", FLOW, BLANK),
    ("confirm only a place to check", LOOK, "self.is_settled() && self.to_check().contains(&frame)", "self.to_check().contains(&frame)", UNIT, "nothing_is_confirmed"),
    ("this is right", BAR, "session.confirm();", "", FLOW, CLICK),
    ("by hand, button", BAR, "session.mark_to_check();", "", FLOW, "the_keyboard_is_enough"),
    ("by hand, from here", LOOK, "wrong.retain(|frame| *frame >= self.frame);", "", UNIT, HAND),
    ("by hand, tool", LOOK, "self.click_again(Tool::Mark);", "", UNIT, HAND),
    ("why, in the bar", LOOK, "(None, Some(words)) => words.into(),", "(None, Some(_)) => String::new(),", UNIT, CALM),
    ("long list in a menu", BAR, "if places.len() as f32 * PLACE < ui.available_width() - CONTROLS {", "if true {", UNIT, "a_long_list_scrolls"),
    ("sheet, under the values", SHEET, "write_line(sheet, last, &warning)?;", "let _ = &warning;", OUT, WARNED),
    ("command line, under the values", "crates/cli/src/report.rs", 'text += &format!("{}: {warning}\\n", analysis.reason.label());', 'let _ = warning;', CLI, "places_near_a_loss"),
    ("why, with a curve", WORKED + "mod.rs", "not_checked(&places, count, self.reason)", "not_checked(&places, count, Reason::Lost)", RULE, HARD),
    ("why, on a graph", DRAWN, "let reason = table.reason();", "let reason = Reason::Lost;", OUT, HARD),
    ("why, in a table", WORKED + "table.rs", "table.with_reason(self.reason)", "table.with_reason(crate::project::Reason::Lost)", RULE, HARD),
    ("why, beside a table", WORKED + "show.rs", "about_to_check(self.reason)", "about_to_check(crate::project::Reason::Lost)", RULE, HARD),
    ("older files", CORE + "project/mod.rs", "    #[serde(default)]\n    pub hard_to_follow", "    pub hard_to_follow", FILE, "without_the_optional_parts"),
    ("on the paper", SHEET, "print_on_one_page(sheet, last)", "print_on_one_page(sheet, top + VALUES)", PAPER, "on_the_paper"),
    ("one row", BAR, "if short && !places.contains(&session.frame()) {", "if false {", FLOW, "the_graph_stays_large"),
    ("no second hint", UI + "prompt.rs", "if session.to_check().contains(&session.frame()) {", "if false {", FLOW, "the_graph_stays_large"),
    ("list after the buttons", BAR, "controls(ui, session, screen, &places);\n                list(ui, session, &places);", "list(ui, session, &places);\n                controls(ui, session, screen, &places);", FLOW, TWICE),
    ("bar when asked", BAR, "is_short(ui) && session.is_check_advice()", "false && session.is_check_advice()", FLOW, "a_short_window_keeps"),
    ("explanation after advice", UI + "remarks.rs", "remarks.get(1).filter(|_| is_short(ui))", "None", HEAD, "an_explanation_stays"),
]
CASES += [
    ("held arrow, any key", UI + "screen.rs", "    Key::ArrowRight,\n", "", FLOW, "an_arrow_key_moves"),
    ("arrow after a look", UI + "keys.rs", " && !is_early", " && { let _ = is_early; true }", FLOW, "an_arrow_key_moves"),
    ("arrow without a picture", UI + "keys.rs", " && !screen.is_blank()", "", FLOW, BLANK),
    ("a loss is kept", DOUBT, "self.was_lost = true;", "", FAST, "a_loss_is_told"),
    ("a loss is kept, window", DOUBT, "self.was_lost = true;", "", UNIT, "a_loss_is_still"),
    ("a loss goes", CORE + "follow.rs", "object.was_lost &= !object.to_check.is_empty();", "", FAST, "a_loss_is_told"),
    ("a loss is saved", CORE + "project/mod.rs", "    #[serde(default)]\n    pub was_lost", "    #[serde(skip)]\n    pub was_lost", FAST, "a_loss_is_told"),
    ("by hand only here", LOOK, "!self.is_settled() || !wrong.contains(&self.frame)", "!self.is_settled() || wrong.is_empty()", UNIT, HAND),
    ("by hand, greyed out", BAR, "ui.add_enabled(can_judge, Button::new(name))", 'ui.add_enabled(can_judge || name.contains("hand"), Button::new(name))', UNIT, PICTURE),
    ("all in one row", BAR, "spacing.button_padding.x = 4.0;", "", FLOW, "the_graph_stays_large"),
]
CASES = CASES[int(sys.argv[1])::6]


def test(where):
    run = subprocess.run(["cargo", "test", "--locked", *where], capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


bad = 0
for where in [w for i, w in enumerate((UNIT, FLOW, CLI, OUT, RULE, FILE, HEAD, PAPER, FAST)) if any(w == c[4] for c in CASES)]:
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
