//! Writes down what to do in the real window (throwaway).
#[allow(dead_code)]
mod person;

use eframe::egui::{Key, vec2};
use person::Person;
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::geom::Point;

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
        self.line("wait 0.6".into());
        self.line(format!("shot {}-{name}", self.name));
    }
    fn fill(&mut self, name: &str, text: &str) {
        self.person.tab_to(name);
        self.person.type_text(text);
        self.person.press(Key::Enter);
    }
    fn press(&mut self, name: &str) {
        self.person.tab_to(name);
        self.person.click(name);
    }
}

#[test]
fn plans() {
    for (name, look, scale) in [("light", "Light", 1.0_f32), ("double", "Dark", 2.0)] {
        let (width, height) = (1366.0, 740.0);
        let person = Person::at(vec2(width / scale, height / scale));
        let lines = vec![format!("window {width} {height} {scale}")];
        let mut plan = Plan { name, person, lines, seen: 0 };
        plan.person.click("Menu");
        plan.person.click(look);
        plan.person.press(Key::Escape);
        plan.person.click("Try the sample clip");
        plan.person.wait("clip", |p| p.shows_video());
        plan.line("wait 6".into());
        plan.person.drag_on_video(RULE.0, RULE.1);
        plan.person.type_text("1");
        plan.person.press(Key::Enter);
        plan.person.click_on_video(demo::pixel(0.0));
        plan.person.wait("tracking", |p| p.is_tracked());
        plan.line("wait 7".into());
        plan.person.click("Tools");
        plan.person.type_text("slope");
        plan.shot("1-list");
        plan.person.press(Key::Enter);
        plan.shot("2-panel");
        plan.press("Turn them by a line");
        plan.person.drag_on_video(Point::new(230.0, 330.0), Point::new(470.0, 230.0));
        plan.shot("3-line");
        plan.person.click("x goes along this line");
        plan.shot("4-along");
        plan.press("Show a grid");
        plan.shot("5-grid");
        plan.fill("Angle of the axes in degrees", "2");
        plan.shot("6-typed");
        plan.fill("Zero from the left edge", "-60");
        plan.shot("7-beside");
        plan.fill("Zero from the left edge", "-900");
        plan.shot("8-far");
        plan.fill("Angle of the axes in degrees", "up");
        plan.shot("9-refused");
        plan.person.press(Key::Escape);
        plan.shot("a-graph");
        plan.line(String::new());
        let path = format!("{}/../../shots/{name}.plan", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(path, plan.lines.join("\n") + "\n").unwrap();
    }
}
