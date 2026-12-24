//! Writes down what to do in the real window, for a script to replay there with
//! a real pointer. Places come from the same layout in the test window.
#![allow(dead_code)]

mod gap;
mod person;

use eframe::egui::{Key, vec2};
use person::Person;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tracker_app::model::{Engine, Job, News};
use tracker_app::native::RULE;
use tracker_core::demo;

struct Plan<'a> {
    name: &'static str,
    person: Person<'a>,
    lines: Vec<String>,
    seen: usize,
}

type Script = Rc<RefCell<VecDeque<News>>>;

struct Slow(gap::Gap, Script);

impl Engine for Slow {
    fn start(&mut self, job: Job) {
        self.0.start(job);
    }
    fn news(&mut self) -> Option<News> {
        let next = self.0.news();
        next.or_else(|| self.1.borrow_mut().pop_front())
    }
}

fn folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    folder.canonicalize().unwrap()
}

impl<'a> Plan<'a> {
    fn new(name: &'static str, person: Person<'a>, size: [f32; 3]) -> Self {
        let [width, height, scale] = size;
        Self {
            name,
            person,
            lines: vec![format!("window {width} {height} {scale}")],
            seen: 0,
        }
    }

    fn catch_up(&mut self) {
        self.lines.extend_from_slice(&self.person.did[self.seen..]);
        self.seen = self.person.did.len();
    }

    fn line(&mut self, line: &str) {
        self.catch_up();
        self.lines.push(line.into());
    }

    fn shot(&mut self, name: &str) {
        self.line(&format!("shot {}-{name}", self.name));
    }

    fn write(mut self) {
        self.catch_up();
        let path = folder().join(format!("{}.plan", self.name));
        std::fs::write(path, self.lines.join("\n") + "\n").unwrap();
    }

    fn quietly(&mut self, act: impl FnOnce(&mut Person<'_>)) {
        self.catch_up();
        act(&mut self.person);
        self.seen = self.person.did.len();
    }

    fn share(&mut self, to: &Path) {
        self.person.click("Menu");
        self.line("wait 0.5");
        self.shot("1-menu");
        self.person.click("Save one file to hand in…");
        self.line("wait 0.5");
        self.shot("2-ask");
        self.person.click("Choose where to save");
        self.line("wait 4");
        self.shot("3-where");
        self.line("key ctrl+a");
        self.line(&format!("type {}", to.display()));
        self.line("wait 1");
        self.line("key Enter");
    }
}

fn at(size: [f32; 3]) -> Person<'static> {
    Person::at(vec2(size[0] / size[2], size[1] / size[2]))
}

const FULL: [f32; 3] = [1366.0, 740.0, 1.0];
const DOUBLE: [f32; 3] = [1366.0, 740.0, 2.0];

#[test]
fn plans() {
    tracker_core::demo::write(&folder().join("plain.mp4")).unwrap();
    let mut plan = Plan::new("share", at(FULL), FULL);
    plan.person.click("Try the sample clip");
    plan.person.wait("clip", |p| p.shows_video());
    // The real program takes longer to open it than the test does.
    plan.line("wait 6");
    plan.person.drag_on_video(RULE.0, RULE.1);
    plan.person.type_text("1");
    plan.person.press(Key::Enter);
    plan.person.click_on_video(demo::pixel(0.0));
    plan.person.wait("tracking to end", |p| p.is_tracked());
    // Tracking in the real window takes a while.
    plan.line("wait 8");
    plan.shot("0-graph");
    plan.share(&folder().join("share.motion"));
    plan.line("wait 3");
    plan.shot("4-saved");
    plan.write();

    let mut plan = Plan::new("open", at(DOUBLE), DOUBLE);
    plan.line("wait 3");
    plan.shot("1-opened");
    plan.line("key ctrl+s");
    plan.line("wait 2");
    plan.shot("2-saved-again");
    plan.write();

    for (name, size) in [("big", DOUBLE), ("whole", FULL)] {
        let script = Script::default();
        let small = vec2(size[0] / size[2], size[1] / size[2]);
        let engine = Slow(gap::Gap::new(), script.clone());
        let mut plan = Plan::new(name, Person::with(small, Box::new(engine)), size);
        plan.person.wait("clip", |p| p.shows_video());
        plan.share(&folder().join("../big.motion"));
        plan.line("wait 1");
        plan.shot("4-copying");
        if name == "big" {
            let to = folder().join("../big.motion");
            plan.quietly(|p| {
                let question = p.question();
                p.answer(question, &to);
                script.borrow_mut().push_back(News::Copying(40));
                p.look();
            });
            plan.line("key ctrl+q");
            plan.line("wait 0.5");
            plan.shot("5-closing");
            plan.line("key Escape");
            plan.line("wait 0.5");
            plan.person.click("Stop saving");
            plan.line("wait 0.2");
            plan.shot("6-stopping");
            plan.line("wait 2");
            plan.shot("7-stopped");
        } else {
            plan.line("wait 60");
            plan.shot("5-too-large");
        }
        plan.write();
    }
    let mut plan = Plan::new("unpack", at(FULL), FULL);
    plan.line("wait 45");
    plan.shot("1-opened");
    plan.write();
}
