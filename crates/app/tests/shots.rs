//! Writes down what to do in the real window, for a script to replay there with
//! a real pointer. Places come from the same layout in the test window.

mod balls;
#[allow(dead_code)]
mod person;

use eframe::egui::{Key, Modifiers, vec2};
use person::Person;
use std::path::{Path, PathBuf};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::Project;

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

    /// Something that the script does in another way.
    fn quietly(&mut self, act: impl FnOnce(&mut Person<'_>)) {
        self.catch_up();
        act(&mut self.person);
        self.seen = self.person.did.len();
    }

    fn look(&mut self, look: &str) {
        self.person.click("Menu");
        self.person.click(look);
        self.person.press(Key::Escape);
    }
}

const FRAMES: usize = 60;
/// Between two frames.
const CONTACT: f64 = 29.5 / 60.0;

/// With 200 g and 300 g, these keep a momentum of 0.08 kg m/s. They bounce while there is
/// still a gap between them, as magnets do.
fn places(t: f64) -> [Point; 2] {
    let speeds = if t < CONTACT {
        [1.0, -0.4]
    } else {
        [-0.512, 0.608]
    };
    let x = |start: f64, speed: f64| start + 300.0 * speed * (t - CONTACT);
    [
        Point::new(x(350.0, speeds[0]), 260.0),
        Point::new(x(410.0, speeds[1]), 260.0),
    ]
}

/// Turn the wheel over the panel, in the script only.
fn wheel(plan: &mut Plan<'_>, clicks: usize) {
    let all = plan.person.window.ctx.content_rect();
    let (x, y) = (all.right() - 40.0, all.center().y);
    plan.line(format!("wheel {x} {y} {clicks}"));
}

fn follow_both(plan: &mut Plan<'_>) {
    plan.person
        .drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
    plan.person.type_text("1");
    plan.person.press(Key::Enter);
    plan.person.click_on_video(places(0.0)[0]);
    plan.person.wait("following", |p| p.is_tracked());
    plan.wait(6.0);
    plan.person.click("Add another object");
    plan.wait(1.0);
    plan.person.click_on_video(places(0.0)[1]);
    plan.person.wait("following", |p| p.is_tracked());
    plan.wait(6.0);
}

fn open_tool(plan: &mut Plan<'_>) {
    plan.person.click("Tools");
    plan.person.type_text("momentum");
    plan.person.press(Key::Enter);
    plan.wait(0.5);
}

fn weigh_both(plan: &mut Plan<'_>) {
    open_tool(plan);
    plan.shot("1-asked");
    plan.person.type_text("200 g");
    plan.person.press(Key::Tab);
    plan.person.type_text("300 g");
    plan.person.press(Key::Enter);
    plan.wait(0.5);
}

fn show_all(plan: &mut Plan<'_>) {
    plan.shot("2-result");
    for part in 3..8 {
        wheel(plan, 3);
        plan.wait(0.5);
        plan.shot(&format!("{part}-further"));
    }
}

/// Save it with the same places as if somebody had put them all there.
fn save_by_hand(person: &mut Person<'_>, file: &Path) {
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, file);
    person.wait("saving", |p| !p.session().is_unsaved());
    let mut project = Project::open(file).unwrap();
    let marks = project.objects.iter_mut().map(|object| &mut object.marks);
    for mark in marks.flat_map(|marks| marks.values_mut()) {
        mark.run = None;
        mark.cov = Cov2::round(0.5);
    }
    project.save(file).unwrap();
}

#[test]
fn plans() {
    let clip = folder().join("knock.mp4");
    std::fs::rename(balls::two_balls(&folder(), FRAMES, places), &clip).unwrap();
    let file = folder().join("hand.motion");
    for (name, look, scale) in [
        ("light", "Light", 1.0),
        ("double", "Light", 2.0),
        ("dark", "Dark", 1.0),
    ] {
        let mut plan = Plan::new(name, scale);
        plan.quietly(|person| {
            person.drop_file(&clip);
            person.wait("clip", |p| p.shows_video());
        });
        plan.wait(4.0);
        plan.look(look);
        follow_both(&mut plan);
        weigh_both(&mut plan);
        show_all(&mut plan);
        plan.catch_up();
        if name == "light" {
            plan.quietly(|person| save_by_hand(person, &file));
        }
        plan.write();
    }
    for (name, look, scale) in [
        ("hand", "Light", 1.0),
        ("hand-double", "Light", 2.0),
        ("hand-dark", "Dark", 1.0),
    ] {
        let mut plan = Plan::new(name, scale);
        plan.quietly(|person| {
            person.drop_file(&file);
            person.wait("project", |p| p.shows_video());
        });
        plan.wait(4.0);
        plan.look(look);
        open_tool(&mut plan);
        show_all(&mut plan);
        plan.write();
    }
}
