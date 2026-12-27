//! A person who wants the frequencies in a swing and a vibration.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;
#[allow(dead_code, reason = "this needs only some of the clips")]
mod swings;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::Path;
use swings::{G, LENGTH, MASS, RULE, STIFFNESS};
use tempfile::tempdir;
use tracker_app::model::{Aim, Work};
use tracker_core::geom::Point;
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const QUANTITY: &str = "Find the frequencies of";
const ACROSS: &str = "Position across, x";
const UP: &str = "Position up, y";
const TWICE: &str = "this period is only half of its period";

fn follow(person: &mut Person<'_>, clip: &Path, at: Point) {
    person.drop_file(clip);
    person.wait("the clip", |p| p.shows_video());
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(at);
    person.wait("tracking to end", |p| p.is_tracked());
}

/// Find it by another name than its own.
fn take(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("fourier");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("frequencies"));
    found(person);
}

fn found(person: &mut Person<'_>) {
    person.wait("the frequencies", |p| p.sees("Period: "));
}

/// The value and the ± of the first line that starts like this.
fn number(person: &Person<'_>, start: &str) -> (f64, f64) {
    let is_it = |node: &AccessKitNode<'_>| node.value().is_some_and(|v| v.starts_with(start));
    let node = person.window.query_all_by(is_it).next().expect("a number");
    let text = node.accesskit_node().value().unwrap();
    let text = text.trim_start_matches(start).replace('\u{a0}', " ");
    let numbers: Vec<f64> = text.split(' ').filter_map(|w| w.parse().ok()).collect();
    assert!(numbers.len() >= 2, "{text}");
    (numbers[0], numbers[1])
}

fn is_about(told: (f64, f64), real: f64) {
    let (value, half) = told;
    assert!(half > 0.0 && half < 0.1 * real, "{value} ± {half}");
    // The clips are not perfect pictures of the motion.
    assert!(
        (value - real).abs() < 1.5 * half,
        "{value} ± {half}, not {real}"
    );
}

/// Seconds for a swing of 10 degrees that dies away for 6 seconds.
fn swing() -> f64 {
    // The square of its size is this part of what it was at first, on average.
    let left = 5.0 * (1.0 - f64::exp(-0.2));
    let wide = 10_f64.to_radians().powi(2) * left;
    std::f64::consts::TAU * (LENGTH / G).sqrt() * (1.0 + wide / 16.0)
}

/// Everything in the panel can be brought into sight.
fn scroll_to(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label_contains(name).scroll_to_me();
    person.look();
    person.look();
}

fn choose(person: &mut Person<'_>, now: &str, quantity: &str) {
    assert!(person.window.query_by_label(QUANTITY).is_some());
    let at = person.find(QUANTITY);
    person.click_at(at);
    assert_ne!(now, quantity);
    person.click(quantity);
}

#[test]
fn a_pendulum_gives_its_period_and_the_height_gives_half_with_a_warning() {
    let folder = tempdir().unwrap();
    let clip = swings::pendulum(folder.path(), 10.0);
    for size in SIZES {
        let mut person = Person::at(size);
        follow(&mut person, &clip, swings::bob(10.0)(0.0));
        take(&mut person);
        assert!(person.window.query_by_label(QUANTITY).is_some());
        is_about(number(&person, "Period: "), swing());
        is_about(number(&person, "1. "), 1.0 / swing());
        assert!(!person.sees(TWICE), "at {size}");
        // In sight without scrolling.
        let first = {
            let mut told = person.window.query_all_by_label_contains("Period: ");
            told.next().unwrap().rect()
        };
        let all = person.window.ctx.content_rect();
        let play = person.window.get_by_label("Play").rect();
        let is_seen = all.contains_rect(first) && first.bottom() <= play.top();
        assert!(size.y < 400.0 || is_seen, "{first:?} at {size}");

        choose(&mut person, ACROSS, UP);
        found(&mut person);
        person.wait("the warning", |p| p.sees(TWICE));
        let (period, _) = number(&person, "Period: ");
        assert!((period / swing() - 0.5).abs() < 0.02, "{period} at {size}");

        person.press_with(Modifiers::COMMAND, Key::Z);
        person.wait("the answer", |p| p.sees("Period: ") && !p.sees(TWICE));
        assert_eq!(person.session().aim(), Aim::InHand);
        is_about(number(&person, "Period: "), swing());
        person.press_with(Modifiers::COMMAND, Key::Y);
        person.wait("the warning", |p| p.sees(TWICE));

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert!(!person.sees("Period: "));
        assert!(!person.session().object().marks.is_empty());
    }
}

/// No mouse at all, and the end of the panel is reached with the arrow keys.
#[test]
fn a_mass_on_a_spring_with_the_keyboard() {
    let folder = tempdir().unwrap();
    let clip = swings::spring(folder.path());
    let real = (STIFFNESS / MASS).sqrt() / std::f64::consts::TAU;
    for size in SIZES {
        let mut person = Person::at(size);
        follow(&mut person, &clip, swings::weight(0.0));
        take(&mut person);
        is_about(number(&person, "1. "), real);
        is_about(number(&person, "Amplitude: "), 50.0 / 380.0);
        assert!(!person.sees(TWICE), "at {size}");
        for note in ["± is a 95 % range", "Strength is the amplitude"] {
            assert!(person.sees(note), "{note} at {size}");
        }
        let last = |p: &Person<'_>| p.window.get_by_label_contains("± is a 95 % range").rect();
        let before = last(&person);
        person.tab_to("Frequencies found");
        person.press(Key::End);
        let after = last(&person);
        let play = person.window.get_by_label("Play").rect();
        assert!(after.top() < before.top(), "{before:?} {after:?} at {size}");
        assert!(after.bottom() <= play.top(), "{after:?} at {size}");
        // The arrows move the panel now, and not the clip.
        let frame = person.session().frame();
        person.press(Key::ArrowUp);
        assert!(last(&person).top() > after.top(), "at {size}");
        assert_eq!(person.session().frame(), frame);
        person.press(Key::Home);
        assert!((last(&person).top() - before.top()).abs() < 1.0);

        person.tab_to("Show all up to");
        person.press(Key::Space);
        assert!(!person.session().project().tools.is_empty());
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().project().tools.is_empty());
        person.tab_to(QUANTITY);
        person.press(Key::Enter);
        person.press(Key::Escape);
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
    }
}

#[test]
fn the_choice_is_saved_and_opened_again() {
    let folder = tempdir().unwrap();
    let clip = swings::pendulum(folder.path(), 10.0);
    let file = folder.path().join("swing.motion");
    let mut person = Person::at(LAPTOP);
    follow(&mut person, &clip, swings::bob(10.0)(0.0));
    take(&mut person);
    assert!(
        person.session().project().tools.is_empty(),
        "nothing chosen"
    );
    choose(&mut person, ACROSS, UP);
    found(&mut person);
    scroll_to(&mut person, "Show all up to");
    let show = person.window.get_by_label_contains("Show all up to").rect();
    person.click_at(show.center());
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
    assert_eq!(project.tools.len(), 1);

    let mut later = Person::at(LAPTOP_AT_200);
    later.drop_file(&file);
    later.wait("the project", |p| p.shows_video());
    take(&mut later);
    later.wait("the warning", |p| p.sees(TWICE));
    assert_eq!(later.session().project(), &project);

    // Anybody may have changed the file.
    let sound = std::fs::read_to_string(&file).unwrap();
    for (from, to) in [
        ("\"Y\"", "-7"),
        ("\"Y\"", "\"Q\""),
        ("\"is_whole\"", "\"w\""),
    ] {
        assert_eq!(sound.matches(from).count(), 1, "{from}");
        std::fs::write(&file, sound.replace(from, to)).unwrap();
        let mut later = Person::at(LAPTOP_AT_200);
        later.drop_file(&file);
        later.wait("the project", |p| p.shows_video());
        let before = later.session().project().clone();
        later.click("Tools");
        later.type_text("fourier");
        let button = later.window.get_by_label("Frequencies");
        assert!(button.accesskit_node().is_disabled(), "{to}");
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project(), &before);
        assert!(!later.session().object().marks.is_empty());
    }
}

/// Those words led to other tools before this one was there.
#[test]
fn it_takes_no_word_from_another_tool() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    for word in ["ruler", "spring", "pendulum", "oscillation"] {
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text(word);
        person.press(Key::Enter);
        let taken = person.session().in_hand();
        assert!(
            taken.is_some_and(|key| key != "frequencies"),
            "{word}: {taken:?}"
        );
        person.press(Key::Escape);
    }
}

#[test]
fn before_there_are_points_it_says_what_to_do() {
    let mut person = Person::at(LAPTOP_AT_200);
    open_sample(&mut person);
    person.click("Tools");
    person.type_text("spectrum");
    assert!(person.sees("Follow the object first."));
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), None);
}

/// Another tool may be saving a film, which must not be lost for this.
#[test]
fn it_waits_for_the_work_of_another_tool() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let desk = &mut person.window.state_mut().desk;
    let wait = std::sync::Mutex::new(wait);
    desk.session_mut()
        .unwrap()
        .start_work(Work::new("other", move |_, _| {
            wait.lock().unwrap().recv().map_err(|why| why.to_string())
        }));
    person.look();
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("fourier");
    person.press(Key::Enter);
    assert!(person.sees("Another tool is still working"));
    assert!(person.session().is_working("other"));
    done.send(()).unwrap();
    person.wait("an answer", |p| p.sees("Before you trust these"));
}

/// The work goes on beside the window, and what is not wanted any more is dropped.
#[test]
fn leaving_stops_the_work_and_a_shorter_part_starts_it_again() {
    let folder = tempdir().unwrap();
    let clip = swings::pendulum(folder.path(), 10.0);
    let mut person = Person::at(LAPTOP);
    follow(&mut person, &clip, swings::bob(10.0)(0.0));
    take(&mut person);
    let (_, long) = number(&person, "1. ");
    let desk = &mut person.window.state_mut().desk;
    let session = desk.session_mut().unwrap();
    session.show(90);
    session.start_here();
    person.window.step();
    assert!(!person.sees("Period: "), "that is the old answer");
    person.press(Key::Escape);
    assert!(!person.session().is_working("frequencies"));
    take(&mut person);
    let (_, short) = number(&person, "1. ");
    assert!(short > 1.5 * long, "{short} {long}");
    assert!(person.sees("The clip is short for this"));
}
