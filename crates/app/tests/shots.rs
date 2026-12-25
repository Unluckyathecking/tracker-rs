//! Writes down what to do in the real window, for a script to replay there.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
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
    for (name, scale) in [("whole", 1.0), ("double", 2.0)] {
        let mut plan = Plan {
            name,
            person: Person::at(vec2(width / scale, height / scale)),
            lines: vec![format!("window {width} {height} {scale}")],
            seen: 0,
        };
        plan.person.click("Try the sample clip");
        plan.person.wait("clip", |p| p.shows_video());
        plan.line("wait 6".into());
        plan.person.drag_on_video(RULE.0, RULE.1);
        plan.person.type_text("1");
        plan.person.press(Key::Enter);
        plan.person.click_the_circle_at(demo::pixel(0.0));
        plan.person.wait("following", |p| p.is_tracked());
        plan.line("wait 6".into());
        plan.person.click("Parabola");
        plan.shot("1-curve");
        plan.person.click("Tools");
        plan.shot("2-tools");
        plan.person.click("Gradient and area");
        plan.shot("3-position");
        plan.person.click("What to draw");
        plan.person.click("Velocity");
        plan.shot("4-velocity");
        let graph = |p: &Person<'_>| {
            let is_graph = |label: String| label.starts_with("Graph of");
            p.window
                .get_by(|node| node.label().is_some_and(is_graph))
                .rect()
        };
        let all = graph(&plan.person);
        let at = |part: f32| all.left_center().lerp(all.right_center(), part);
        plan.person.drag(at(0.25), at(0.6));
        plan.shot("5-part");
        plan.person.click("What to draw");
        plan.person.click("Acceleration");
        plan.shot("6-acceleration");
        plan.person.click("Direction");
        plan.person.click("Overall");
        plan.shot("7-overall");
        plan.person.click("Done");
        plan.shot("8-done");
        let path = folder().join(format!("{name}.plan"));
        std::fs::write(path, plan.lines.join("\n") + "\n").unwrap();
    }
}
