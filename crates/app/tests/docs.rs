//! Writes down how to get the pictures that the guides use, for a script to replay in the
//! real window with a real pointer. Places come from the same layout in the test window.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, vec2};
use egui_kittest::kittest::Queryable;
use person::Person;
use person::sample::open_sample;
use std::path::{Path, PathBuf};
use tracker_app::model::{Aim, Tool};
use tracker_app::native::RULE;
use tracker_core::demo;

struct Plan<'a> {
    name: &'static str,
    person: Person<'a>,
    lines: Vec<String>,
}

fn folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    folder.canonicalize().unwrap()
}

/// Inside of the real window, which fills the screen by itself.
fn window() -> (f32, f32) {
    let text = std::fs::read_to_string(folder().join("size")).unwrap();
    let (width, height) = text.trim().split_once(' ').unwrap();
    (width.parse().unwrap(), height.parse().unwrap())
}

impl Plan<'_> {
    fn new(name: &'static str, clip: &str) -> Self {
        let (width, height) = window();
        Self {
            name,
            person: Person::at(vec2(width, height)),
            lines: vec![format!("window {width} {height} 1 {clip}")],
        }
    }

    fn line(&mut self, line: String) {
        self.lines.append(&mut self.person.did);
        self.lines.push(line);
    }

    fn wait(&mut self, seconds: f32) {
        self.line(format!("wait {seconds}"));
    }

    fn shot(&mut self, name: &str) {
        self.wait(1.0);
        self.line(format!("shot {}-{name}", self.name));
    }

    fn write(mut self) {
        self.lines.append(&mut self.person.did);
        let path = folder().join(format!("{}.plan", self.name));
        std::fs::write(path, self.lines.join("\n") + "\n").unwrap();
    }

    fn open(&mut self) {
        self.person.click("Menu");
        self.person.click("Light");
        self.person.press(Key::Escape);
        open_sample(&mut self.person);
        self.wait(6.0);
    }

    fn follow(&mut self) {
        // A click before the circle has been on show for a while only asks.
        let at = self.person.on_screen(demo::pixel(0.0));
        self.line(format!("rest {} {} 3", at.x, at.y));
        assert!(!self.person.click_the_circle_at(demo::pixel(0.0)));
        self.person.wait("following", |p| p.is_tracked());
        self.wait(6.0);
    }
}

fn set_length(person: &mut Person<'_>) {
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
}

fn light() {
    let mut plan = Plan::new("light", "");
    plan.open();
    set_length(&mut plan.person);
    plan.person.click("Unit of length");
    plan.shot("4-units");
    plan.person.press(Key::Escape);
    plan.person.click("Set length");
    plan.follow();
    plan.person.click("Parabola");
    plan.shot("7-fit");
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = plan
        .person
        .window
        .get_by(|n| n.label().is_some_and(is_graph));
    let middle = graph.rect().center();
    plan.person.click_at(middle);
    plan.wait(1.0);
    for (kind, name) in [
        ("Velocity", "9-velocity"),
        ("Acceleration", "9-acceleration"),
    ] {
        plan.person.click("What to draw");
        plan.person.click(kind);
        plan.shot(name);
    }
    plan.person.click("What to draw");
    plan.person.click("Position");
    plan.person.click("Tools");
    plan.person.type_text("ruler");
    plan.person.press(Key::Enter);
    plan.person.drag_on_video(RULE.0, RULE.1);
    plan.shot("a-tape");
    plan.write();
}

fn hand() {
    let mut plan = Plan::new("hand", "");
    plan.open();
    set_length(&mut plan.person);
    plan.person.press(Key::Enter);
    plan.person.click("Mark by hand");
    let mut clicks = 0;
    while plan.person.session().aim() == Aim::Object(Tool::Mark) {
        let is_shown = |p: &Person<'_>| p.window.state().is_up_to_date();
        plan.person.wait("picture", is_shown);
        let session = plan.person.session();
        let time = session.clip.time(session.frame());
        plan.person.click_on_video(demo::pixel(time));
        clicks += 1;
        assert!(clicks <= demo::FRAMES);
    }
    plan.shot("7-marked");
    plan.write();
}

/// Work to be offered again once the program has been killed.
fn killed() {
    let clip = "throw.mp4";
    demo::write(&folder().join(clip)).unwrap();
    let mut plan = Plan::new("killed", clip);
    plan.person.drop_file(&folder().join(clip));
    plan.person.wait("clip", |p| p.shows_video());
    plan.person.did.clear();
    plan.wait(4.0);
    plan.person.click("Menu");
    plan.person.click("Light");
    plan.person.press(Key::Escape);
    plan.person.drag_on_video(demo::ROD.0, demo::ROD.1);
    plan.person.type_text("1");
    plan.person.press(Key::Enter);
    plan.follow();
    plan.write();
}

#[test]
fn plans() {
    light();
    hand();
    killed();
}
