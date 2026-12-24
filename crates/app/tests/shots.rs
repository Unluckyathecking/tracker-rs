//! Writes down what to do in the real window, for a script to replay there with
//! a real pointer. Places come from the same layout in the test window.
#![allow(dead_code)]

mod person;

use eframe::egui::{Key, vec2};
use egui_kittest::kittest::Queryable;
use person::Person;
use std::path::{Path, PathBuf};
use tracker_app::model::Format;
use tracker_app::native::RULE;
use tracker_core::demo;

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

impl Plan<'_> {
    fn new(name: &'static str, width: f32, height: f32, scale: f32) -> Self {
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

    fn to_the_object(&mut self) {
        self.shot("1-start");
        self.person.click("Try the sample clip");
        self.person.wait("clip", |p| p.shows_video());
        self.wait(6.0);
        self.shot("2-length");
        if self.name == "dark" {
            self.person.drag_on_video(RULE.0, RULE.1);
        } else {
            self.person.click_on_video(RULE.0);
            self.shot("3-one-end");
            self.person.click_on_video(RULE.1);
        }
        self.shot("3-line");
        self.person.type_text("1");
        self.person.press(Key::Enter);
        self.shot("4-object");
    }

    fn whole_flow(&mut self) {
        self.to_the_object();
        self.person.click_on_video(demo::pixel(0.0));
        self.line(format!("burst {}-5-following", self.name));
        self.person.wait("following", |p| p.is_tracked());
        self.wait(6.0);
        self.shot("6-graph");
        self.person.click("Parabola");
        self.shot("7-fit");
        // They show by themselves in a larger window.
        if self.name == "double" {
            self.person.click("More detail");
            self.wait(0.5);
            self.shot("7-start-values");
            self.person.click("More detail");
        }
        let graph = self
            .person
            .window
            .get_by(|n| n.label().is_some_and(|l| l.starts_with("Graph of")));
        self.person.click_at(graph.rect().center());
        self.wait(1.0);
        self.shot("8-frame");
        self.person.click("What to draw");
        self.person.click("Velocity");
        self.wait(1.0);
        self.shot("9-velocity");
    }

    /// Something that the script does in another way.
    fn quietly(&mut self, act: impl FnOnce(&mut Person<'_>)) {
        self.catch_up();
        act(&mut self.person);
        self.seen = self.person.did.len();
    }

    /// Answer the system's own dialog for a file.
    fn save_as(&mut self, name: &str, shot: &str) {
        self.wait(4.0);
        self.shot(shot);
        // Or the dialog keeps the ending.
        self.line("key ctrl+a".into());
        self.line(format!("type {}", folder().join(name).display()));
        self.wait(1.0);
        self.line("key Enter".into());
        self.wait(3.0);
    }
}


impl Plan<'_> {
    fn graph(&mut self) {
        self.look("Light");
        self.person.click("Try the sample clip");
        self.person.wait("clip", |p| p.shows_video());
        self.wait(6.0);
        self.shot("0-nothing-yet");
        self.person.drag_on_video(RULE.0, RULE.1);
        self.person.type_text("1");
        self.person.press(Key::Enter);
        self.person.click_on_video(demo::pixel(0.0));
        self.person.wait("following", |p| p.is_tracked());
        self.wait(6.0);
    }

    fn save(&mut self, format: Format, name: &str) {
        self.person.click("Export");
        self.person.click(&format!("{}…", format.name()));
        let file = format!("{name}.{}", format.ending());
        self.save_as(&file, &format!("dialog-{file}"));
    }
}

#[test]
fn plans() {
    let mut plan = Plan::new("export", 1200.0, 720.0, 1.0);
    plan.graph();
    plan.person.click("Parabola");
    plan.person.click("Export");
    plan.wait(0.5);
    plan.shot("1-menu");
    plan.person.click("Copy for a spreadsheet");
    plan.wait(1.0);
    plan.shot("2-copied");
    plan.line("paste copied.tsv".into());
    for format in Format::ALL {
        plan.save(format, "parabola");
    }
    plan.shot("3-saved");
    plan.person.click("What to draw");
    plan.person.click("Velocity");
    plan.wait(0.5);
    plan.save(Format::Png, "velocity");
    plan.shot("4-velocity");
    plan.person.click("What to draw");
    plan.person.click("Position");
    plan.person.click("Straight line");
    plan.wait(0.5);
    for format in Format::ALL {
        plan.save(format, "line");
    }
    plan.shot("5-line");
    plan.person.click("Menu");
    plan.person.click("About Open Physics Tracker");
    plan.wait(0.5);
    plan.shot("6-about");
    plan.write();

    let mut plan = Plan::new("double", 1366.0, 740.0, 2.0);
    plan.graph();
    plan.person.click("Parabola");
    plan.person.click("Export");
    plan.wait(0.5);
    plan.shot("1-menu");
    plan.person.click("Copy for a spreadsheet");
    plan.wait(0.5);
    plan.shot("2-copied");
    plan.write();

    let mut plan = Plan::new("small", 960.0, 640.0, 2.0);
    plan.graph();
    plan.shot("1-graph");
    plan.person.click("Menu");
    let at = plan
        .person
        .window
        .get_by(|n| n.label().is_some_and(|l| l.starts_with("Export")));
    plan.person.click_at(at.rect().center());
    plan.wait(0.5);
    plan.shot("2-menu");
    plan.write();
}
