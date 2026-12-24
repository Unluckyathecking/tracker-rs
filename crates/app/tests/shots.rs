//! Writes down what to do in the real window, for a script to replay there with
//! a real pointer. Places come from the same layout in the test window.

#[allow(dead_code)]
mod person;

use eframe::egui::{Key, Role, vec2};
use egui_kittest::kittest::Queryable;
use person::Person;
use std::path::{Path, PathBuf};

struct Plan<'a> {
    name: &'static str,
    person: Person<'a>,
    lines: Vec<String>,
    seen: usize,
}

fn folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    folder.canonicalize().unwrap()
}

/// Inside of the real window, which fills the screen by itself.
fn window() -> (f32, f32) {
    let Ok(text) = std::fs::read_to_string(folder().join("size")) else {
        return (1366.0, 749.0);
    };
    let (width, height) = text.trim().split_once(' ').unwrap();
    (width.parse().unwrap(), height.parse().unwrap())
}

impl Plan<'_> {
    fn new(name: &'static str, scale: f32) -> Self {
        let (width, height) = window();
        Self {
            name,
            person: Person::at(vec2(width / scale, height / scale)),
            lines: vec![format!("window {width} {height} {scale}")],
            seen: 0,
        }
    }

    fn catch_up(&mut self) {
        self.lines.extend_from_slice(&self.person.did[self.seen..]);
        self.seen = self.person.did.len();
    }

    fn line(&mut self, line: String) {
        self.catch_up();
        self.lines.push(line);
    }

    fn wait(&mut self, seconds: f32) {
        self.line(format!("wait {seconds}"));
    }

    fn shot(&mut self, name: &str) {
        self.line(format!("shot {}-{name}", self.name));
    }

    fn write(mut self) {
        self.catch_up();
        let path = folder().join(format!("{}.plan", self.name));
        std::fs::write(path, self.lines.join("\n") + "\n").unwrap();
    }

    fn look(&mut self, look: &str) {
        self.person.click("Menu");
        self.person.click(look);
        self.person.press(Key::Escape);
    }
}

fn row(person: &Person<'_>, place: usize) -> eframe::egui::Pos2 {
    let rows = person.window.query_all_by(|node| node.role() == Role::Row);
    let mut at: Vec<_> = rows.map(|node| node.rect().center()).collect();
    at.sort_by(|a, b| a.y.total_cmp(&b.y));
    at[place]
}

fn table(name: &'static str, look: &str, scale: f32) {
    let mut plan = Plan::new(name, scale);
    plan.look(look);
    // The clip needs time to open before the first drag, and the ball to be followed.
    plan.person.click("Try the sample clip");
    plan.person.wait("clip", |p| p.shows_video());
    plan.wait(6.0);
    let (from, to) = tracker_app::native::RULE;
    plan.person.drag_on_video(from, to);
    plan.person.type_text("1");
    plan.person.press(Key::Enter);
    let ball = tracker_core::demo::pixel(0.0);
    plan.person.click_on_video(ball);
    plan.person.wait("following", |p| p.is_tracked());
    plan.wait(8.0);
    plan.shot("0-graph");
    // A gap.
    plan.person.press(Key::Home);
    for _ in 0..3 {
        plan.person.press(Key::ArrowRight);
    }
    plan.person.press(Key::Delete);
    plan.person.click("Table");
    plan.wait(1.0);
    plan.shot("1-table");
    plan.person.click_at(row(&plan.person, 2));
    plan.wait(1.0);
    plan.shot("2-row");
    let (a, b) = (row(&plan.person, 1), row(&plan.person, 4));
    plan.person.drag(a, b);
    plan.wait(0.5);
    plan.shot("3-cells");
    plan.person.click("Columns");
    plan.wait(0.5);
    plan.shot("4-columns");
    let tick = plan
        .person
        .window
        .get_by_role_and_label(Role::CheckBox, "Frame");
    let at = tick.rect().center();
    plan.person.click_at(at);
    plan.person.click("Speed (speed / m s⁻¹)");
    plan.person.press(Key::Escape);
    plan.wait(0.5);
    plan.shot("5-more-columns");
    plan.person.click("y / m");
    plan.wait(0.5);
    plan.shot("6-sorted");
    plan.person.click("More detail");
    plan.wait(0.5);
    plan.shot("7-detail");
    plan.person.click("More detail");
    plan.person.click("More");
    plan.wait(0.5);
    plan.shot("8-more");
    plan.person.press(Key::Escape);
    plan.person.click("Show graph");
    plan.wait(1.0);
    plan.shot("9-back");
    plan.write();
}

#[test]
fn plans() {
    table("table", "Light", 1.0);
    table("dark-table", "Dark", 1.0);
    table("double-table", "Light", 2.0);
}
