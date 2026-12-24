"""Takes the new code out piece by piece and says which tests notice."""

import pathlib
import re
import subprocess
import sys

UI, MODEL = "crates/app/src/ui/", "crates/app/src/model/"
LINE, VIDEO, HEADER = UI + "length_line.rs", UI + "video.rs", UI + "header.rs"
PROMPT, ASK = UI + "prompt.rs", UI + "distance.rs"
LENGTH, KEPT = MODEL + "session/length.rs", MODEL + "session/line.rs"
SESSION, CHANGE = MODEL + "session.rs", MODEL + "session/change.rs"
FAR, TAPE = MODEL + "distance.rs", "crates/app/src/tools/tape/mod.rs"
TAPES = "crates/app/src/tools/tape/model.rs"
CORE = "crates/core/src/"
ABOUT, ANALYSIS, NOTES = CORE + "analysis/distance.rs", CORE + "analysis/mod.rs", CORE + "analysis/notes.rs"
SHOW, SCALE = CORE + "analysis/show.rs", CORE + "calibration.rs"

PIECES = [
    ("hiding does nothing", LINE, ".filter(|_| active || !session.is_line_hidden())", ".filter(|_| true)"),
    ("hidden at the Length step too", LINE, ".filter(|_| active || !session.is_line_hidden())", ".filter(|_| !session.is_line_hidden())"),
    ("hand over the line", LINE, "if active && screen.first_end.is_none() && is_pointed_at", "if false && is_pointed_at"),
    ("handles while the second end is chosen", LINE, "Aim::Length => screen.first_end.is_none(),", "Aim::Length => true,"),
    ("no handles beside the graph", LINE, "Aim::Nothing => session.is_settled(),", "Aim::Nothing => false,"),
    ("handles while tracking", LINE, "Aim::Nothing => session.is_settled(),", "Aim::Nothing => true,"),
    ("handles at the Object step", LINE, "        _ => false,\n    };\n    if let Some(length)", "        _ => true,\n    };\n    if let Some(length)"),
    ("the number does not lead to the step", LINE, "            session.go_to(Step::Length);\n", "            let _ = Step::Length;\n"),
    ("the number does not lead to the box", LINE, "            screen.wants_length = true;\n", ""),
    ("a middle on a short line", LINE, "if ends[0].distance(ends[1]) >= ROOM_FOR_MIDDLE", "if ends[0].distance(ends[1]) >= 0.0 * ROOM_FOR_MIDDLE"),
    ("only the exact line can be dragged", LINE, "const REACH: f32 = 8.0;", "const REACH: f32 = 0.0;"),
    ("every drag moves the line", LINE, "const REACH: f32 = 8.0;", "const REACH: f32 = 1e6;"),
    ("a drag past the ends counts as on the line", LINE, "part.clamp(0.0, 1.0)", "part"),
    ("a drag after a first click moves the line", LINE, "session.line().filter(|_| screen.first_end.is_none())", "session.line()"),
    ("last movement with the release", LINE, "response.dragged() || response.drag_stopped();", "response.dragged();"),
    ("the line waits at the edge", LINE, "grip = grip + (after - before);", "let _ = (after, before);\n        grip = view.to_video(now);"),
    ("a drag of the line is not finished", LINE, "        session.settle();\n        screen.wants_length = session.is_drafting();", "        screen.wants_length = session.is_drafting();"),
    ("no box after a drag of the line", LINE, "        screen.wants_length = session.is_drafting();\n", ""),
    ("an old length on a new line", LINE, "length, .. }) if !session.is_drafting() =>", "length, .. }) if true =>"),
    ("the picture may change under the middle", LINE, '"Middle of the line", view.scale);\n    screen.is_held |= handle.is_held();', '"Middle of the line", view.scale);'),
    ("the picture may change under an end", LINE, "        screen.is_held |= handle.is_held();\n        if active", "        if active"),
    ("the middle ignores the scale of the view", LINE, "let by = by / view.scale;", "let by = by;"),
    ("an end is not finished", LINE, "        if handle.is_let_go() {\n            session.settle();\n        }\n", ""),
    ("only the middle moves the line", VIDEO, "if length_line::drag(ui, response, session, screen, view) {", "if false && length_line::drag(ui, response, session, screen, view) {"),
    ("a tick without a line", HEADER, "desk.session_mut().filter(|session| session.has_line())", "desk.session_mut()"),
    ("a tick while tracking", HEADER, "ui.add_enabled(session.is_settled(), tick)", "ui.add_enabled(true, tick)"),
    ("no word why hiding failed", HEADER, "session.hide_line(!shown)\n    {\n        desk.problem = Some(why);", "session.hide_line(!shown)\n    {\n        let _ = why;"),
    ("no word why the answer was not kept", PROMPT, "if let Err(why) = done.inner {\n                desk.problem = Some(why);", "if let Err(why) = done.inner {\n                let _ = why;"),
    ("the menu does not show the typed unit", PROMPT, "Ok((_, typed)) => typed,", "Ok(_) => session.length_unit,"),
    ("no way back to the box after a Yes", PROMPT, "screen.wants_length |= distance::ask(ui, session)?;", "distance::ask(ui, session)?;"),
    ("a unit chosen on the menu does not win", LENGTH, "        if Unit::typed(&self.length_text).is_some() {\n            self.length_text", "        if false {\n            self.length_text"),
    ("an answer stays for a new line", LENGTH, "        self.asked = Distance::default();\n", ""),
    ("the line leaves the picture", LENGTH, "by.clamp(-low.max(0.0), high.max(0.0))", "{\n                let _ = (low, high);\n                by\n            }"),
    ("a new line does not move", LENGTH, "        if self.draft.is_some() {\n            self.draft = Some((a, b));", "        if false {\n            self.draft = Some((a, b));"),
    ("an end can be put on the other", LENGTH, "            && a.distance(b) >= SHORTEST\n", ""),
    ("the answer is not kept with the length", LENGTH, "                line::keep(p, asked);", "                let _ = (&p, asked, line::keep);"),
    ("another length forgets the answer", LENGTH, "self.draft.map(|_| self.asked)", "Some(self.asked)"),
    ("hiding writes over what cannot be read", KEPT, "        let kept = self.kept()?;\n        self.set_part(", "        let kept = self.kept().unwrap_or_default();\n        self.set_part("),
    ("an answer that does not fit is found out late", KEPT, "            self.project().clone().set_part(KEY, &kept)?;\n", ""),
    ("distances from a file are not checked for the menu", KEPT, "unwrap_or_default().distance.checked()", "unwrap_or_default().distance"),
    ("undoing a length does not lead back", CHANGE, "if change != SET_LENGTH && parts", "if parts"),
    ("the question closes after a No", ASK, "        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)\n", "        .close_behavior(PopupCloseBehavior::CloseOnClick)\n"),
    ("answers do not look like buttons", ASK, "        .style(StyleModifier::default());", "        .style(StyleModifier::from(eframe::egui::containers::menu::menu_style));"),
    ("a Yes is not kept", ASK, "        session.set_distance(Distance::Same)?;\n", ""),
    ("a Yes does not close the question", ASK, "        ui.close();\n", ""),
    ("typed distances are not kept", ASK, "            session.set_distance(typed)?;\n", ""),
    ("a Yes loses to the distances", ASK, "if typed != now && !yes {", "if typed != now {"),
    ("a typed distance is not finished", ASK, "        if field.drag_stopped() || field.lost_focus() {\n            session.settle();\n        }\n", "        let _ = field;\n"),
    ("an answer is not finished", ASK, "        session.set_distance(Distance::Other { line, motion })?;\n        session.settle();", "        session.set_distance(Distance::Other { line, motion })?;"),
    ("the middle is not finished", LINE, "    if handle.is_let_go() {\n        session.settle();\n    }\n    let hint", "    let hint"),
    ("a new length shows the line again", KEPT, "&AboutLine { distance, ..kept });", "&{\n            let _ = kept;\n            AboutLine { distance, ..AboutLine::default() }\n        });"),
    ("what a later version kept is dropped", ABOUT, "#[serde(default, deny_unknown_fields)]", "#[serde(default)]"),
    ("what a later version said of the distance is dropped", ABOUT, "#[serde(deny_unknown_fields)]\n", ""),
    ("an answer writes over what cannot be read", KEPT, "        let kept = self.kept()?;\n        let kept = AboutLine", "        let kept = self.kept().unwrap_or_default();\n        let kept = AboutLine"),
    ("distances from a file are not checked for the doubt", ABOUT, "Ok(about.distance.checked())", "Ok(about.distance)"),
    ("a doubt without a line", ABOUT, "if !matches!(self.calibration.scale, Some(Scale::Line { .. })) {", "if false && !matches!(self.calibration.scale, Some(Scale::Line { .. })) {"),
    ("silent about what cannot be read", ABOUT, "Err(_) => Some(UNREADABLE.into()),", "Err(_) => Some(UNREADABLE.into()).filter(|_| false),"),
    ("large and small the wrong way round", ABOUT, "if line > motion {", "if line < motion {"),
    ("multiply and divide the wrong way round", ABOUT, '("large", "divide", line / motion,', '("large", "multiply", line / motion,'),
    ("a doubt for nearly equal distances", ABOUT, '(by != "1").then(', "true.then("),
    ("a Yes counts as nothing said", ABOUT, "self != Self::Unknown && self.doubt().is_none()", "false && self.doubt().is_none()"),
    ("nothing said counts as a Yes", ABOUT, "self != Self::Unknown && self.doubt().is_none()", "self.doubt().is_none()"),
    ("a No counts as a Yes", ABOUT, "self != Self::Unknown && self.doubt().is_none()", "self != Self::Unknown"),
    ("no doubt in the analysis", ANALYSIS, "distance_doubt: self.distance_doubt(),", "distance_doubt: None,"),
    ("no doubt in the notes", NOTES, "        project.distance_doubt(),\n", ""),
    ("no doubt in the short note of a table", SHOW, 'format!("{doubt} {} {tracking}", self.not_covered)', 'format!("{} {tracking}", self.not_covered)'),
    ("no doubt in the long note of a table", SHOW, 'format!("{doubt}{}", self.about_table())', 'format!("{}", self.about_table())'),
    ("the lens is not doubted after a Yes", SCALE, 'format!("{AS_FAR}, and does not cover {LENS}.")', 'format!("{AS_FAR}.")'),
    ("no doubt beside the results", SESSION, "            .chain(doubt.clone())\n", ""),
    ("the doubt is said twice", SESSION, "        let notes = notes.filter(|note| doubt.as_ref() != Some(*note));\n", ""),
    ("a typed unit is forgotten", PROMPT, "        session.retyped(&before);\n", "        let _ = &before;\n"),
    ("a unit in passing is kept", LENGTH, "if before.starts_with(now) && without_unit(before) == without_unit(now) {", "if false {"),
    ("deleting a unit forgets it", LENGTH, "for text in [before, now] {", "for text in [now] {"),
    ("another unit in the box is not asked about", PROMPT, "match session.same_number() {", "match session.same_number().filter(|_| false) {"),
    ("another length is asked about too", LENGTH, "(typed == length && !self.is_drafting())", "(!self.is_drafting())"),
    ("a new line is asked about too", LENGTH, "(typed == length && !self.is_drafting())", "(typed == length)"),
    ("the words push the box off the window", PROMPT, "                    ui.set_max_width(ui.available_width() - LENGTH_BOX);\n", ""),
    ("marks stay behind", LENGTH, "                    *mark = *mark + by;", "                    let _ = (&mark, by);"),
    ("a new line has the old marks", LENGTH, "                p.calibration.marks_between.clear();\n", ""),
    ("a lens counts as an even scale", LENGTH, "calibration.lens.bulge == 0.0 && ", ""),
    ("marks count as an even scale", LENGTH, " && calibration.marks_between.is_empty()", ""),
    ("a promise that moving the line changes nothing", LINE, "if session.is_scale_even() {", "if true {"),
    ("a distance in centimetres is taken for metres", FAR, "unit.turn(far, Unit::Metres)", "Unit::Metres.turn(far, unit).and(Some(far))"),
    ("any distance is taken", FAR, "metres.filter(|far| *far <= FARTHEST)", "metres.filter(|_| FARTHEST > 0.0)"),
    ("the number before stays if the new one cannot be read", ASK, "Some(far.unwrap_or(0.0))", "far.ok()"),
    ("no word why a distance was not taken", ASK, "                data.insert_temp(field.id, Wrong(why));\n", "                let _ = why;\n"),
    ("the reason stays", ASK, "None => data.remove::<Wrong>(field.id),", "None => {}"),
    ("the reason of another line", ASK, "        ui.data_mut(|data| data.remove_by_type::<Wrong>());\n", ""),
    ("no doubt beside the tapes", TAPE, "if let Some(doubt) = session.project().distance_doubt() {", "if let Some(doubt) = session.project().distance_doubt().filter(|_| false) {"),
    ("no word in the panel on which tapes are right", TAPE, 'format!("{doubt} {}", model::AS_FAR)', "doubt.clone()"),
    ("the doubt is out of sight below the tapes", TAPE, "            ui.label(RichText::new(told)", "            ui.add_space(400.0);\n            ui.label(RichText::new(told)"),
    ("no word in the table on which tapes are right", TAPES, 'Some(_) => format!("{AS_FAR} "),', "Some(_) => String::new(),"),
    ("tapes are always told apart", TAPES, "        None => String::new(),\n    };\n    let note", '        None => format!("{AS_FAR} "),\n    };\n    let note'),
    ("the note of a tape is lost", TAPES, 'format!("Tape measure: {as_far}{}", about_uncertainty(session))', 'format!("Tape measure: {as_far}")'),
    ("a unit after a refused number is lost", LENGTH, "if let Some(unit) = Unit::typed(text) {", "if let Ok((_, unit)) = self.length_unit.read(text) {"),
    ("a unit after a refused number beats the menu", LENGTH, "if Unit::typed(&self.length_text).is_some() {", "if self.typed_length().is_ok() {"),
    ("no word that the marks go", PROMPT, "if session.drops_marks() =>", "if false && session.drops_marks() =>"),
    ("the marks go for any line", LENGTH, "self.is_drafting() && !self.project().calibration.marks_between.is_empty()", "!self.project().calibration.marks_between.is_empty()"),
    ("the graph is spoken of too early", PROMPT, "if session.can_go_to(Step::Graph) {", "if true {"),
    ("the picture moves under the button", VIDEO, "is_down && before.width()", "false && is_down && before.width()"),
    ("the picture moves as the button is let go", VIDEO, "screen.is_held || pressed", "pressed"),
    ("the picture moves as the button goes down", VIDEO, "screen.is_held || pressed.is_some_and(|at| before.contains(at))", "{\n            let _ = (pressed, before);\n            screen.is_held\n        }"),
    ("the picture stays when the graph comes", VIDEO, "is_down && before.width() == now.width()", "is_down"),
    ("no plural units", "crates/app/src/model/length.rs", '"cm" | "cms" | ', '"cm" | '),
    ("no unit written out", "crates/app/src/model/length.rs", '"centimetre" | "centimetres" | "centimeter" | "centimeters"', '"centimetre"'),
]

TESTS = ["--lib", "--test", "length_line", "--test", "distance", "--test", "still", "--test", "units", "--test", "tape", "--test", "flow", "--test", "command"]
CRATES = ["-p", "tracker-core", "-p", "tracker-app", "-p", "tracker-cli"]


def check():
    for name, path, old, _ in PIECES:
        found = pathlib.Path(path).read_text().count(old)
        assert found == 1, f"{name}: found {found} times in {path}"


def run():
    command = ["cargo", "test", "--locked", *CRATES, "--no-fail-fast", *TESTS]
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired:
        return "never ended", []
    said = done.stdout + done.stderr
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", said, re.M)))
    if "could not compile" in said:
        why = re.search(r"^error.*(?:\n.*){0,8}", said, re.M)
        return "DOES NOT COMPILE: " + (why.group(0) if why else ""), []
    return ("ok" if done.returncode == 0 else "failed"), failed


def main():
    check()
    if len(sys.argv) < 3:
        print(len(PIECES), "pieces, each found once")
        return
    part, parts = int(sys.argv[1]), int(sys.argv[2])
    print("RESULT with everything:", *run(), flush=True)
    for name, path, old, new in PIECES[part::parts]:
        file = pathlib.Path(path)
        whole = file.read_text()
        file.write_text(whole.replace(old, new))
        state, failed = run()
        file.write_text(whole)
        word = "NOT NOTICED" if state == "ok" else state
        print(f"RESULT {name}: {word}", *failed, sep="\n    ", flush=True)


main()
