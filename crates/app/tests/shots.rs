//! What to do in the real window, for a script to replay with a real pointer.
#[allow(dead_code)]
mod person;
use eframe::egui::{Key, Pos2, pos2, vec2};
use egui_kittest::kittest::Queryable;
use person::Person;
use person::sample::graph_the_sample;
use std::path::Path;

const MENU: &str = "Speed, loop, start and end";

struct Plan<'a> {
    name: &'static str,
    person: Person<'a>,
    lines: Vec<String>,
    seen: usize,
}

impl Plan<'_> {
    fn line(&mut self, line: String) {
        self.lines.extend_from_slice(&self.person.did[self.seen..]);
        self.seen = self.person.did.len();
        self.lines.push(line);
    }
    fn shot(&mut self, name: &str) {
        self.line("wait 1".into());
        self.line(format!("shot {}-{name}", self.name));
    }
    fn tape(&self, frame: usize) -> Pos2 {
        let tape = self.person.window.get_by_label("Frame").rect();
        pos2(
            tape.left() + 8.0 + frame as f32 / 59.0 * (tape.width() - 16.0),
            tape.center().y,
        )
    }
    fn end(&mut self, name: &str, from: usize, to: usize) {
        let hand = self.person.find(name);
        let by = self.tape(to) - self.tape(from);
        self.person.drag(hand, hand + by);
    }
}

fn plan(name: &'static str, look: &str, scale: f32) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    let size = std::fs::read_to_string(folder.join("size")).unwrap();
    let size: Vec<f32> = size
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    let mut plan = Plan {
        name,
        person: Person::at(vec2(size[0], size[1]) / scale),
        lines: vec![format!("window {} {} {scale}", size[0], size[1])],
        seen: 0,
    };
    plan.person.click("Menu");
    plan.person.click(look);
    plan.person.press(Key::Escape);
    let has_asked = graph_the_sample(&mut plan.person);
    // The real circle takes a moment to come, and so does a question.
    let did = &mut plan.person.did;
    let last = did.len() - 1;
    let first = last - usize::from(has_asked);
    if has_asked {
        did.insert(last, "wait 2".into());
    }
    let rest = did[first].replacen("click", "rest", 1);
    did.insert(first, "wait 2".into());
    did.insert(first, rest);
    // The real one takes a moment to open and to follow.
    let open = plan
        .person
        .did
        .iter()
        .position(|did| did.starts_with("drag"))
        .unwrap();
    plan.person.did.insert(open, "wait 6".into());
    plan.line("wait 6".into());
    plan.shot("1-whole");
    plan.person.click(MENU);
    plan.person.look();
    plan.shot("2-menu");
    plan.person.click("Quarter speed");
    plan.person.click(MENU);
    plan.person.click("Loop");
    plan.person.click(MENU);
    plan.person.look();
    plan.shot("3-chosen");
    plan.person.press(Key::Escape);
    let number = plan
        .person
        .window
        .query_all_by_label_contains("Go to another time or frame than");
    let number = number.last().unwrap().rect().center();
    plan.person.click_at(number);
    plan.shot("4-box");
    plan.person.type_text("99");
    plan.person.press(Key::Enter);
    plan.shot("5-no-such-frame");
    plan.person.press(Key::Backspace);
    plan.person.press(Key::Enter);
    plan.shot("6-frame-9");
    plan.end("Start of the part used", 0, 20);
    let at = plan.tape(4);
    plan.person.click_at(at);
    plan.shot("7-not-used");
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../shots")
        .join(format!("{name}.plan"));
    std::fs::write(path, plan.lines.join("\n") + "\n").unwrap();
}

#[test]
fn plans() {
    plan("play", "Light", 1.0);
    plan("play-dark", "Dark", 1.0);
    plan("play-double", "Light", 2.0);
}
