//! Writes down what to do in the real window, for a script to replay there.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, vec2};
use person::Person;
use std::path::{Path, PathBuf};
use tracker_app::native::RULE;
use tracker_core::demo;

fn folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    folder.canonicalize().unwrap()
}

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
}

#[test]
fn plans() {
    let size = std::fs::read_to_string(folder().join("size")).unwrap();
    let (width, height) = size.trim().split_once(' ').unwrap();
    let (width, height): (f32, f32) = (width.parse().unwrap(), height.parse().unwrap());
    for (name, scale) in [("cm", 1.0), ("double-cm", 2.0)] {
        let mut plan = Plan {
            name,
            person: Person::at(vec2(width / scale, height / scale)),
            lines: vec![format!("window {width} {height} {scale}")],
            seen: 0,
        };
        plan.person.click("Menu");
        plan.person.click("Light");
        plan.person.press(Key::Escape);
        plan.person.click("Try the sample clip");
        plan.person.wait("clip", |p| p.shows_video());
        plan.line("wait 6".into());
        plan.person.drag_on_video(RULE.0, RULE.1);
        plan.person.type_text("100 cm");
        plan.shot("1-typed");
        plan.person.click("Same distance away?");
        plan.person.click("No");
        plan.shot("2-no");
        for (name, far, shot) in [
            ("line", "250 cm", "3-line"),
            ("motion", "2,500", "4-unread"),
            ("motion", "2", "5-distances"),
        ] {
            plan.person
                .click(&format!("Camera to the {name}, in metres"));
            plan.person.type_text(far);
            plan.person.press(Key::Enter);
            plan.shot(shot);
        }
        plan.person.click("Set length");
        plan.person.click_the_circle_at(demo::pixel(0.0));
        plan.person.wait("following", |p| p.is_tracked());
        plan.line("wait 6".into());
        plan.person.click("Parabola");
        plan.shot("6-doubt");
        plan.person.click("Change the length, 100 cm");
        plan.shot("7-again");
        plan.person.click("Unit of length");
        plan.person.click("mm");
        plan.shot("8-unit");
        plan.person.click("Unit of length");
        plan.person.click("cm");
        plan.person.click("Set length");
        plan.person.click("Tools");
        plan.person.type_text("ruler");
        plan.person.press(Key::Enter);
        plan.person.drag_on_video(RULE.0, RULE.1);
        plan.shot("9-tape");
        let path = folder().join(format!("{name}.plan"));
        std::fs::write(path, plan.lines.join("\n") + "\n").unwrap();
    }
}
