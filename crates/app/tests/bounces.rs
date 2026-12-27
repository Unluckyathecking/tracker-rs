//! A person who marks where a ball bounced.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, Vec2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::{Path, PathBuf};
use tempfile::tempdir;
use tracker_app::model::Step;
use tracker_core::analysis::Quantity;
use tracker_core::geom::Point;
use tracker_core::project::{Bounce, Project};
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

const RATE: f64 = 60.0;
const FRAMES: usize = 60;
/// Pixels to the metre.
const METRE: f64 = 260.0;
/// Between two frames.
const HIT: f64 = 28.4 / RATE;
const KEPT: f64 = 0.8;
const G: f64 = 9.81;

/// Dropped from rest, and moving slowly sideways.
fn place(t: f64) -> Point {
    let height = if t < HIT {
        G * (HIT * HIT - t * t) / 2.0
    } else {
        let since = t - HIT;
        KEPT * G * HIT * since - G * since * since / 2.0
    };
    Point::new(200.0 + 0.5 * METRE * t, 420.0 - METRE * height)
}

fn film(folder: &Path) -> PathBuf {
    let path = folder.join("bounce.mp4");
    let scene = Scene::default();
    let pose = |frame: usize| Pose {
        centre: place(frame as f64 / RATE),
        angle: 0.3,
    };
    let pictures = (0..FRAMES).map(|frame| scene.render(pose(frame), frame as u64));
    encode(&path, RATE, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}

fn graph_it(person: &mut Person<'_>, folder: &Path) {
    person.drop_file(&film(folder));
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(Point::new(100.0, 450.0), Point::new(100.0 + METRE, 450.0));
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(place(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    assert_eq!(person.session().object().marks.len(), FRAMES);
}

fn take_it(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("bounce");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("bounces"));
}

/// Turn the wheel over the panel until all of this can be seen.
fn reach(person: &mut Person<'_>, name: &str) {
    let window = person.window.ctx.content_rect();
    let over = window.right_center() - vec2(40.0, 0.0);
    person.window.event(Event::PointerMoved(over));
    for _ in 0..80 {
        let rect = person.window.get_by_label_contains(name).rect();
        // The panel scrolls, and ends above this button.
        let lowest = person.window.get_by_label("Play").rect().top();
        if rect.top() > 60.0 && rect.bottom() < lowest {
            return;
        }
        let down = if rect.bottom() >= lowest { -40.0 } else { 40.0 };
        person.window.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            source: MouseWheelSource::Unknown,
            delta: vec2(0.0, down),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
        });
        person.look();
    }
    panic!("{name} is out of reach");
}

/// The largest error of the vertical speeds within four frames of the bounce.
fn worst(person: &Person<'_>) -> f64 {
    let analysis = person.session().analysis();
    let near = analysis
        .rows
        .iter()
        .filter(|row| (25..33).contains(&row.frame));
    let errors = near.map(|row| {
        let t = row.frame as f64 / RATE;
        let truth = if t < HIT {
            -G * t
        } else {
            KEPT * G * HIT - G * (t - HIT)
        };
        let speed = analysis.value(row, Quantity::Vy).expect("it has a speed");
        (speed.value - truth).abs()
    });
    errors.fold(0.0, f64::max)
}

const MARK: Bounce = Bounce {
    before: 28,
    after: 29,
};
const ACCEPT: &str = "Accept frames 28 and 29";

fn marks<'a>(person: &'a Person<'_>) -> &'a [Bounce] {
    &person.session().object().bounces
}

fn accept_undo_and_leave(size: Vec2) {
    let folder = tempdir().unwrap();
    let mut person = Person::at(size);
    graph_it(&mut person, folder.path());
    assert!(worst(&person) > 1.0, "{}", worst(&person));
    take_it(&mut person);
    // Nothing is marked by itself.
    assert!(marks(&person).is_empty());
    reach(&mut person, ACCEPT);
    person.click(ACCEPT);
    assert_eq!(marks(&person), [MARK]);
    assert!(worst(&person) < 0.15, "{}", worst(&person));
    for words in [
        "Speed just before: 4.",
        "Speed just after: 3.",
        "Vertical speed after ÷ before = 0.",
    ] {
        reach(&mut person, words);
        let line = person.window.get_by_label_contains(words);
        let line = line.accesskit_node().value().unwrap();
        assert!(line.contains('±'), "{line} at {size}");
    }
    let bounce = person.session().analysis().bounces().remove(0);
    let ratio = bounce.ratio.unwrap();
    assert!((ratio.value - KEPT).abs() < 1.96 * ratio.sigma, "{ratio:?}");

    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(marks(&person).is_empty());
    // Undoing it changed nothing else, and the tool is still there.
    assert_eq!(person.session().in_hand(), Some("bounces"));
    assert_eq!(person.session().object().marks.len(), FRAMES);
    person.press_with(Modifiers::COMMAND, Key::Y);
    assert_eq!(marks(&person), [MARK]);
    reach(&mut person, "Remove bounce 1");
    person.click("Remove bounce 1");
    assert!(marks(&person).is_empty());
    person.press_with(Modifiers::COMMAND, Key::Z);
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    assert_eq!(person.session().step(), Step::Graph);
    assert_eq!(marks(&person), [MARK]);
}

#[test]
fn a_bounce_is_accepted_and_undone_in_the_smallest_window() {
    accept_undo_and_leave(SMALLEST);
}

#[test]
fn a_bounce_is_accepted_and_undone_on_a_laptop() {
    accept_undo_and_leave(LAPTOP_AT_200);
    accept_undo_and_leave(LAPTOP);
}

/// No mouse once there is a graph.
#[test]
fn a_bounce_can_be_marked_with_the_keyboard() {
    for size in [SMALLEST, LAPTOP] {
        let folder = tempdir().unwrap();
        let mut person = Person::at(size);
        graph_it(&mut person, folder.path());
        take_it(&mut person);
        person.press(Key::Home);
        for _ in 0..28 {
            person.press(Key::ArrowRight);
        }
        assert_eq!(person.session().frame(), 28);
        person.tab_to("Mark between frames 28 and 29");
        person.press(Key::Enter);
        assert_eq!(marks(&person), [MARK]);
        person.tab_to("Remove bounce 1");
        person.press(Key::Enter);
        assert!(marks(&person).is_empty());
        person.tab_to("Mark in frame 28");
        person.press(Key::Space);
        assert_eq!(marks(&person), [Bounce::during(28).unwrap()]);
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
    }
}

#[test]
fn a_mark_that_is_off_is_told_and_moved_as_one_step() {
    let folder = tempdir().unwrap();
    let mut person = Person::at(LAPTOP);
    graph_it(&mut person, folder.path());
    take_it(&mut person);
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.show(30);
    person.look();
    person.click("Mark between frames 30 and 31");
    assert!(person.sees("Does bounce 1 belong between frames 28 and 29?"));
    person.click("Move bounce 1 there");
    assert_eq!(marks(&person), [MARK]);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(marks(&person), [Bounce::after(30)]);
}

#[test]
fn marks_are_saved_with_the_project_and_open_again() {
    let folder = tempdir().unwrap();
    let (file, table) = (folder.path().join("b.motion"), folder.path().join("b.csv"));
    let mut person = Person::at(LAPTOP);
    graph_it(&mut person, folder.path());
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    // As a file from before there were marks.
    let before = std::fs::read_to_string(&file).unwrap();
    assert!(!before.contains("bounces"));

    take_it(&mut person);
    person.click(ACCEPT);
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());
    assert_eq!(Project::open(&file).unwrap(), project);
    let text = std::fs::read_to_string(&table).unwrap();
    assert!(text.contains("marked between frames 28 and 29"), "{text}");

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    take_it(&mut person);
    person.find("Remove bounce 1");

    let old = folder.path().join("old.motion");
    std::fs::write(&old, before).unwrap();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&old);
    person.wait("the project to open", |p| p.shows_video());
    assert!(marks(&person).is_empty());
    assert!(worst(&person) > 1.0);
}
