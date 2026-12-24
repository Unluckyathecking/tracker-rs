//! Writes down what to do in the real window, for a script to replay there with
//! a real pointer. Places come from the same layout in the test window.

mod balls;
#[allow(dead_code)]
mod person;

use eframe::egui::{Key, vec2};
use egui_kittest::kittest::Queryable;
use person::Person;
use std::path::{Path, PathBuf};
use tracker_core::geom::Point;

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

    /// Once its circle is on show.
    fn rest_and_click(&mut self, at: Point) {
        let place = self.person.on_screen(at);
        self.line(format!("hover {} {}", place.x, place.y));
        self.wait(2.0);
        if self.person.click_the_circle_at(at) {
            let yes = self.person.did.pop().unwrap();
            self.wait(2.0);
            self.person.did.push(yes);
        }
    }

    /// Too soon for a circle, so that the program asks.
    fn click_and_say_yes(&mut self, at: Point) {
        self.person.click_on_video(at);
        self.person.wait("a question", |p| p.session().is_asking());
        self.wait(2.0);
        self.shot("2-question");
        self.person.click_on_video(at);
    }

    fn look(&mut self, look: &str) {
        self.person.click("Menu");
        self.person.click(look);
        self.person.press(Key::Escape);
    }
}

fn places(t: f64) -> [Point; 2] {
    [
        Point::new(120.0 + 330.0 * t, 330.0 - 600.0 * t + 700.0 * t * t),
        Point::new(500.0 - 210.0 * t, 330.0),
    ]
}

/// The second ball is gone after half of the clip.
fn lost(t: f64) -> [Point; 2] {
    let [one, other] = places(t);
    let gone = Point::new(-200.0, -200.0);
    [one, if t < 0.4 { other } else { gone }]
}

#[test]
fn plans_to_check() {
    let clip = folder().join("lost.mp4");
    let made = folder().join("made");
    std::fs::create_dir_all(&made).unwrap();
    std::fs::rename(balls::two_balls(&made, 50, lost), &clip).unwrap();
    for (name, look, scale) in [
        ("lost", "Light", 1.0),
        ("lost-double", "Light", 2.0),
        ("lost-dark", "Dark", 1.0),
    ] {
        let mut plan = Plan::new(name, scale);
        plan.quietly(|person| {
            person.drop_file(&clip);
            person.wait("clip", |p| p.shows_video());
        });
        plan.wait(4.0);
        plan.look(look);
        plan.person
            .drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
        plan.person.type_text("1");
        plan.person.press(Key::Enter);
        plan.rest_and_click(places(0.0)[0]);
        plan.person.wait("following", |p| p.is_tracked());
        plan.wait(5.0);
        plan.person.click("Add another object");
        plan.wait(1.0);
        plan.click_and_say_yes(places(0.0)[1]);
        plan.person.wait("following", |p| p.session().is_settled());
        plan.wait(5.0);
        plan.shot("1-stopped");
        plan.person.click("Finish here");
        plan.person.click("Straight line");
        plan.wait(0.5);
        plan.shot("2-check");
        plan.person.click("Object A");
        plan.wait(0.5);
        plan.shot("3-other");
        plan.write();
    }
}

/// The first ball stays where it is.
fn at_rest(t: f64) -> [Point; 2] {
    [places(0.0)[0], places(t)[1]]
}

#[test]
fn plans_with_one_at_rest() {
    let clip = folder().join("still.mp4");
    let made = folder().join("made-still");
    std::fs::create_dir_all(&made).unwrap();
    std::fs::rename(balls::two_balls(&made, 50, at_rest), &clip).unwrap();
    for (name, look, scale) in [
        ("still", "Light", 1.0),
        ("still-dark", "Dark", 1.0),
        ("still-double", "Light", 2.0),
        ("still-double-dark", "Dark", 2.0),
    ] {
        let mut plan = Plan::new(name, scale);
        plan.quietly(|person| {
            person.drop_file(&clip);
            person.wait("clip", |p| p.shows_video());
        });
        plan.wait(4.0);
        plan.look(look);
        plan.person
            .drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
        plan.person.type_text("1");
        plan.person.press(Key::Enter);
        plan.rest_and_click(places(0.0)[0]);
        plan.person.wait("following", |p| p.is_tracked());
        plan.wait(5.0);
        plan.shot("1-one");
        plan.person.click("Add another object");
        plan.wait(1.0);
        plan.click_and_say_yes(places(0.0)[1]);
        plan.person.wait("following", |p| p.is_tracked());
        plan.wait(5.0);
        plan.shot("3-both");
        let warnings = plan.person.session().warnings();
        println!("WARNINGS {name}: {warnings:#?}");
        // They are open already in a window with room.
        let button = plan.person.window.query_by_label("More detail").is_some();
        if scale > 1.0 && button {
            plan.person.click("More detail");
            plan.wait(0.5);
            plan.shot("4-detail");
        }
        plan.write();
    }
}

#[test]
fn plans() {
    let clip = folder().join("balls.mp4");
    std::fs::rename(balls::two_balls(&folder(), 50, places), &clip).unwrap();
    for (name, look, scale) in [
        ("light", "Light", 1.0),
        ("dark", "Dark", 1.0),
        ("double", "Light", 2.0),
        ("double-dark", "Dark", 2.0),
    ] {
        let mut plan = Plan::new(name, scale);
        plan.quietly(|person| {
            person.drop_file(&clip);
            person.wait("clip", |p| p.shows_video());
        });
        plan.wait(4.0);
        plan.look(look);
        plan.person
            .drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
        plan.person.type_text("1");
        plan.person.press(Key::Enter);
        plan.rest_and_click(places(0.0)[0]);
        plan.person.wait("following", |p| p.is_tracked());
        plan.wait(5.0);
        plan.shot("1-one");
        plan.person.click("Add another object");
        plan.wait(1.0);
        plan.shot("2-asked");
        plan.click_and_say_yes(places(0.0)[1]);
        plan.person.wait("following", |p| p.is_tracked());
        plan.wait(5.0);
        plan.shot("3-both");
        plan.person.click("Parabola");
        plan.wait(0.5);
        plan.shot("4-fit");
        plan.person.click("Change Object A");
        plan.wait(0.5);
        plan.shot("5-menu");
        plan.person.click("Green triangle");
        plan.wait(0.5);
        plan.shot("6-green");
        plan.person.click("Hide it");
        plan.wait(0.5);
        plan.shot("7-hidden");
        plan.person.click("Change Object A");
        plan.person.click("Remove object");
        plan.wait(0.5);
        plan.shot("8-moved");
        plan.write();
    }
}
