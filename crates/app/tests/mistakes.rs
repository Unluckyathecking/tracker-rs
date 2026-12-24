//! A person who has made a mistake, and one whose clip only looks as if they had.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use person::sample::open_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tracker_app::model::{Aim, Step};
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::project::Project;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

const LENGTH: &str = "Are the length of the scale and its unit right?";
const SLOW: &str = "Was this filmed in slow motion?";

/// Frames a second at which the throw is filmed here.
const FILMED: f64 = 120.0;

/// The throw of the sample, played at this many frames a second.
fn throw(folder: &Path, played: f64) -> PathBuf {
    let path = folder.join(format!("played at {played}.mp4"));
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let pictures = (0..FILMED as usize).map(|frame| {
        let t = frame as f64 / FILMED;
        let (centre, angle) = (demo::pixel(t), 5.0 * t);
        scene.render(Pose { centre, angle }, frame as u64)
    });
    let codec = Codec::Mpeg4 { quality: 3 };
    encode(&path, played, codec, None, pictures).unwrap();
    path
}

/// Type this for the length of the rule, and follow the ball to a graph.
fn graph(person: &mut Person<'_>, length: &str) {
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text(length);
    person.press(Key::Enter);
    person.click_on_video(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
}

fn graph_the_sample(size: Vec2, length: &str) -> Person<'static> {
    let mut person = Person::at(size);
    open_sample(&mut person);
    graph(&mut person, length);
    person
}

fn graph_the_file(file: &Path) -> Person<'static> {
    let mut person = Person::at(LAPTOP);
    person.drop_file(file);
    person.wait("the clip to open", |p| p.shows_video());
    graph(&mut person, "1");
    person
}

fn ask(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("mistake");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("mistakes"));
}

fn new_folder(name: &str) -> PathBuf {
    let name = format!("tracker-mistakes-{name}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Windows refuses while a file is still being read, which ends soon after its
/// window has closed.
fn remove(folder: &Path) {
    let start = Instant::now();
    while let Err(why) = std::fs::remove_dir_all(folder) {
        assert!(start.elapsed() < Duration::from_secs(20), "{why}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The question is there without looking for it, and the length can be put right.
#[test]
fn a_length_in_the_wrong_unit_is_asked_about_until_it_is_typed_again() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graph_the_sample(size, "100");
        assert!(person.sees(LENGTH), "at {size}");
        assert!(!person.sees(SLOW));
        // Nothing was changed for the user.
        let scale = person.session().project().calibration.clone();
        ask(&mut person);
        person.find("The length is right");
        assert_eq!(person.session().project().calibration, scale);

        person.click("Go to the length");
        assert_eq!(person.session().step(), Step::Length);
        assert_eq!(person.session().aim(), Aim::Length);
        person.click("Length");
        person.type_text("100 cm");
        person.press(Key::Enter);
        assert_eq!(person.session().step(), Step::Graph);
        assert!(!person.sees(LENGTH), "at {size}");
    }
}

/// As many centimetres as the other had metres.
#[test]
fn a_right_length_in_centimetres_is_not_asked_about() {
    let mut person = graph_the_sample(LAPTOP, "100 cm");
    assert!(!person.sees(LENGTH) && !person.sees(SLOW));
    ask(&mut person);
    person.find("There is nothing to ask about these points.");
    // Which is no proof that all is well.
    assert!(person.sees("does not mean that nothing is wrong"));
    assert!(person.window.query_by_label("Forget my answers").is_none());
}

/// The fall is as fast in every unit, however the unit was chosen.
#[test]
fn the_unit_makes_no_difference_to_what_is_asked() {
    for (length, is_wrong) in [
        ("1", false),
        ("100 cm", false),
        ("1000 mm", false),
        ("100", true),
        ("10000 cm", true),
        ("100000 mm", true),
    ] {
        let mut person = graph_the_sample(LAPTOP, length);
        for unit in ["mm", "cm", "m"] {
            person.click("Unit of the graph");
            person.click(unit);
            assert_eq!(person.session().project().calibration.unit, unit);
            assert_eq!(person.sees(LENGTH), is_wrong, "{length} in {unit}");
        }
    }
}

#[test]
fn what_is_doubted_about_a_curve_is_told_before_any_question() {
    let mut person = graph_the_sample(LAPTOP_AT_200, "100");
    assert!(person.sees(LENGTH));
    person.click("Line");
    let remarks = person.session().remarks();
    let place = |words: &str| {
        let found = remarks.iter().position(|r| r.text.starts_with(words));
        found.unwrap_or_else(|| panic!("{words} in {remarks:#?}"))
    };
    assert_eq!(place("The curve misses the points"), 0);
    assert!(place(LENGTH) > 0);
    assert!(person.sees("The curve misses the points"));
    assert!(!person.sees(LENGTH));
}

#[test]
fn slow_motion_is_asked_about_until_it_is_set_or_answered() {
    let folder = new_folder("slow");
    let mut person = graph_the_file(&throw(&folder, 30.0));
    assert!(person.sees(SLOW));
    assert_eq!(person.session().project().filmed_at, None);

    // Set the speed that it was filmed at.
    person.click("Slow motion?");
    person.click("120");
    assert_eq!(person.session().project().filmed_at, Some(FILMED));
    assert!(!person.sees(SLOW) && !person.sees(LENGTH));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project().filmed_at, None);
    assert!(person.sees(SLOW));

    // Or say that all is well, with no mouse.
    let numbers = person.session().analysis().clone();
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("mistake");
    person.press(Key::Enter);
    person.tab_to("It was not slow motion");
    person.press(Key::Enter);
    assert!(!person.sees(SLOW));
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    assert!(!person.sees(SLOW));
    assert_eq!(person.session().analysis(), &numbers);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(person.sees(SLOW));
    person.press_with(Modifiers::COMMAND, Key::Y);
    assert!(!person.sees(SLOW));

    let file = folder.join("throw.motion");
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().step(), Step::Graph);
    assert!(!person.sees(SLOW));
    ask(&mut person);
    person.click("Forget my answers");
    person.click("Done");
    assert!(person.sees(SLOW));
    drop(person);
    remove(&folder);
}

/// The very same pictures, played as fast as they were filmed.
#[test]
fn a_clip_filmed_fast_and_played_as_fast_is_not_asked_about() {
    let folder = new_folder("fast");
    let person = graph_the_file(&throw(&folder, FILMED));
    assert!(!person.sees(SLOW) && !person.sees(LENGTH));
    drop(person);
    remove(&folder);
}
