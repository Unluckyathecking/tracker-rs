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
TOOLS, FAR = MODEL + "session/tools.rs", MODEL + "distance.rs"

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
    ("the middle is not finished", LINE, "    if handle.is_let_go() {\n        session.settle();\n    }\n    handle\n", "    handle\n"),
    ("an end is not finished", LINE, "        if handle.is_let_go() {\n            session.settle();\n        }\n", ""),
    ("only the middle moves the line", VIDEO, "if length_line::drag(ui, response, session, screen, view) {", "if false && length_line::drag(ui, response, session, screen, view) {"),
    ("a tick without a line", HEADER, "desk.session_mut().filter(|session| session.has_line())", "desk.session_mut()"),
    ("a tick while tracking", HEADER, "ui.add_enabled(session.is_settled(), tick)", "ui.add_enabled(true, tick)"),
    ("no word why hiding failed", HEADER, "session.hide_line(!shown)\n    {\n        desk.problem = Some(why);", "session.hide_line(!shown)\n    {\n        let _ = why;"),
    ("no word why the answer was not kept", PROMPT, "if let Err(why) = done.inner {\n                desk.problem = Some(why);", "if let Err(why) = done.inner {\n                let _ = why;"),
    ("the menu does not show the typed unit", PROMPT, "Ok((_, typed)) => typed,", "Ok(_) => session.length_unit,"),
    ("no way back to the box after a Yes", PROMPT, "screen.wants_length |= distance::ask(ui, session)?;", "distance::ask(ui, session)?;"),
    ("a unit chosen on the menu does not win", LENGTH, "        if self.typed_length().is_ok() {\n            self.length_text", "        if false {\n            self.length_text"),
    ("an answer stays for a new line", LENGTH, "        self.asked = Distance::default();\n", ""),
    ("the line leaves the picture", LENGTH, "by.clamp(-low.max(0.0), high.max(0.0))", "{\n                let _ = (low, high);\n                by\n            }"),
    ("a new line does not move", LENGTH, "        if self.draft.is_some() {\n            self.draft = Some((a, b));", "        if false {\n            self.draft = Some((a, b));"),
    ("an end can be put on the other", LENGTH, "            && a.distance(b) >= SHORTEST\n", ""),
    ("the answer is not kept with the length", LENGTH, "                line::keep(p, asked);", "                let _ = (&p, asked, line::keep);"),
    ("another length forgets the answer", LENGTH, "self.draft.map(|_| self.asked)", "Some(self.asked)"),
    ("a new length shows the line again", KEPT, "&Kept { distance, ..kept });", "&{\n            let _ = kept;\n            Kept { distance, ..Kept::default() }\n        });"),
    ("what a later version kept is dropped", KEPT, "#[serde(default, deny_unknown_fields)]", "#[serde(default)]"),
    ("what a later version said of the distance is dropped", FAR, "#[serde(deny_unknown_fields)]\n", ""),
    ("hiding writes over what cannot be read", KEPT, "        let kept = self.kept()?;\n        self.set_part(", "        let kept = self.kept().unwrap_or_default();\n        self.set_part("),
    ("an answer writes over what cannot be read", KEPT, "        let kept = self.kept()?;\n        let kept = Kept", "        let kept = self.kept().unwrap_or_default();\n        let kept = Kept"),
    ("an answer that does not fit is found out late", KEPT, "            self.project().clone().set_part(KEY, &kept)?;\n", ""),
    ("distances from a file are not checked for the menu", KEPT, "unwrap_or_default().distance.checked()", "unwrap_or_default().distance"),
    ("distances from a file are not checked for the doubt", KEPT, "Ok(kept) => kept.distance.checked().doubt()", "Ok(kept) => kept.distance.doubt()"),
    ("a doubt without a line", KEPT, "        if !self.has_line() {\n", "        if false {\n"),
    ("silent about what cannot be read", KEPT, "Err(_) => Some(UNREADABLE.into()),", "Err(_) => None.or(Some(UNREADABLE)).filter(|_| false).map(Into::into),"),
    ("no doubt beside the results", SESSION, "            .chain(self.distance_doubt())\n", ""),
    ("undoing a length does not lead back", CHANGE, "if change != SET_LENGTH && parts", "if parts"),
    ("no doubt in the table and exports", TOOLS, "let Some(doubt) = self.distance_doubt() else {", "let Some(doubt) = self.distance_doubt().filter(|_| false) else {"),
    ("no doubt in the short note", TOOLS, 'brief: format!("{doubt} {}", covered.brief)', "brief: covered.brief.clone()"),
    ("no doubt in the long note", TOOLS, 'full: format!("{doubt} {}", covered.full)', "full: covered.full.clone()"),
    ("large and small the wrong way round", FAR, "if percent > 0.0 {", "if percent < 0.0 {"),
    ("the distances the wrong way round", FAR, "(line / motion - 1.0)", "(motion / line - 1.0)"),
    ("the question closes after a No", ASK, "        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)\n", "        .close_behavior(PopupCloseBehavior::CloseOnClick)\n"),
    ("answers do not look like buttons", ASK, "        .style(StyleModifier::default());", "        .style(StyleModifier::from(eframe::egui::containers::menu::menu_style));"),
    ("a Yes is not kept", ASK, "        session.set_distance(Distance::Same)?;\n", ""),
    ("a Yes does not close the question", ASK, "        ui.close();\n", ""),
    ("typed distances are not kept", ASK, "            session.set_distance(typed)?;\n", ""),
    ("a Yes loses to the distances", ASK, "if typed != now && !yes {", "if typed != now {"),
    ("distances are not rounded", ASK, "(100.0 * now).round() / 100.0", "now"),
    ("a typed distance is not finished", ASK, "        if field.drag_stopped() || field.lost_focus() {\n            session.settle();\n        }\n", "        let _ = field;\n"),
    ("an answer is not finished", ASK, "        session.set_distance(Distance::Other { line, motion })?;\n        session.settle();", "        session.set_distance(Distance::Other { line, motion })?;"),
]

TESTS = ["--lib", "--test", "length_line", "--test", "distance", "--test", "units", "--test", "flow"]


def check():
    for name, path, old, _ in PIECES:
        found = pathlib.Path(path).read_text().count(old)
        assert found == 1, f"{name}: found {found} times in {path}"


def run():
    command = ["cargo", "test", "--locked", "-p", "tracker-app", "--no-fail-fast", *TESTS]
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
