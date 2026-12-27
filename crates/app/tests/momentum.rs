//! A student who is led through a collision to the momentum before and after.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Role, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::{TempDir, tempdir};
use tracker_app::model::{Step, Tool};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const FRAMES: usize = 60;
/// Between two frames.
const CONTACT: f64 = 29.5 / 60.0;
/// Of the known length, which is 1 m.
const RULE: [Point; 2] = [Point::new(100.0, 420.0), Point::new(400.0, 420.0)];

/// With 200 g and 300 g, these keep a momentum of 0.08 kg m/s, and the energy goes from
/// 0.124 J to 0.0817 J.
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

fn open(person: &mut Person<'_>, clip: &Path) {
    person.drop_file(clip);
    person.wait("the clip", |p| p.shows_video());
}

fn take_guide(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("practical");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("guide"));
}

/// Press a button of the panel, which scrolls when there is little room.
fn press(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
    person.click(name);
}

/// The same with nothing but the keyboard.
fn key(person: &mut Person<'_>, name: &str) {
    person.tab_to(name);
    person.press(Key::Enter);
}

fn fill(person: &mut Person<'_>, name: &str, text: &str) {
    press(person, name);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.press(Key::Delete);
    person.type_text(text);
    person.press(Key::Enter);
}

fn has(person: &Person<'_>, name: &str) -> bool {
    person.window.query_by_label(name).is_some()
}

fn set_length(person: &mut Person<'_>) {
    person.drag_on_video(RULE[0], RULE[1]);
    person.type_text("1");
    person.press(Key::Enter);
    assert!(person.session().is_done(Step::Length));
}

fn follow(person: &mut Person<'_>, which: usize) {
    person.click_the_circle_at(places(0.0)[which]);
    person.wait("tracking to end", |p| p.is_tracked());
}

/// Click it in every frame that comes up, as long as frames come up.
fn mark(person: &mut Person<'_>, which: usize) {
    for _ in 0..FRAMES {
        if person.session().tool() != Some(Tool::Mark) {
            return;
        }
        let frame = person.session().frame();
        person.wait("the picture", |p| p.window.state().is_up_to_date());
        person.click_on_video(places(frame as f64 / 60.0)[which]);
    }
    panic!("it never ends");
}

/// The values in the lines that begin like this, in the order that they are shown.
fn values(person: &Person<'_>, start: &str) -> Vec<f64> {
    let labels = person.window.query_all_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && text.starts_with(start)
    });
    let texts = labels.map(|label| label.accesskit_node().value().unwrap());
    let numbers = texts.filter_map(|text| {
        let text = text[start.len()..].replace('−', "-");
        let end = text.find(char::is_whitespace)?;
        text[..end].trim_start_matches('(').parse().ok()
    });
    numbers.collect()
}

fn is_right(person: &Person<'_>, size: Vec2) {
    let (before, after) = (values(person, "Before: "), values(person, "After: "));
    for (found, real) in [
        (before[0], 0.08),
        (after[0], 0.08),
        (before[before.len() - 1], 0.124),
        (after[after.len() - 1], 0.0817),
    ] {
        let off = (found - real).abs();
        assert!(
            off < 0.004,
            "{found}, not {real}, at {size}: {before:?} {after:?}"
        );
    }
}

/// A project with both followed, and one with the same places as if put by hand. No masses.
fn projects(folder: &TempDir) -> [PathBuf; 2] {
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    open(&mut person, &clip);
    set_length(&mut person);
    follow(&mut person, 0);
    person.click("Add another object");
    follow(&mut person, 1);
    let files = ["followed.motion", "by hand.motion"].map(|name| folder.path().join(name));
    save(&mut person, &files[0]);
    let mut project = Project::open(&files[0]).unwrap();
    let marks = project.objects.iter_mut().map(|object| &mut object.marks);
    for mark in marks.flat_map(|marks| marks.values_mut()) {
        mark.run = None;
        mark.cov = Cov2::round(0.5);
    }
    project.save(&files[1]).unwrap();
    files
}

fn save(person: &mut Person<'_>, file: &Path) {
    person.window.state_mut().desk.save_to(file.to_owned());
    person.wait("saving", |p| !p.session().is_unsaved());
}

/// At the guide with everything done, from a project of [`projects`].
fn done(file: &Path, size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    open(&mut person, file);
    take_guide(&mut person);
    press(&mut person, "Conservation of momentum");
    fill(&mut person, "Mass of Object A", "200 g");
    fill(&mut person, "Mass of Object B", "300 g");
    person
}

/// From the clip to the result, with nothing done but what the guide says.
#[test]
fn a_collision_is_led_from_the_clip_to_the_momentum() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in SIZES {
        let mut person = Person::at(size);
        open(&mut person, &clip);
        take_guide(&mut person);
        press(&mut person, "Conservation of momentum");
        assert!(person.sees("Step 2 of 6: Set a known length."), "at {size}");
        press(&mut person, "Hints for filming");
        assert!(person.sees("Use a level track"));

        press(&mut person, "Go and set it");
        assert_eq!(person.session().step(), Step::Length);
        assert!(has(&person, "Guide") && !has(&person, "Next step"));
        set_length(&mut person);
        person.click("Next step");
        assert!(person.sees("Step 3 of 6: Mark one object."), "at {size}");
        press(&mut person, "Mark it by hand");
        assert_eq!(person.session().tool(), Some(Tool::Mark));
        mark(&mut person, 0);
        person.click("Next step");
        assert!(person.sees("Step 4 of 6: Mark the other"), "at {size}");
        press(&mut person, "Mark it by hand");
        assert_eq!(person.session().frame(), 0);
        mark(&mut person, 1);
        person.click("Next step");
        assert!(person.sees("Step 5 of 6: Type both masses."), "at {size}");
        assert!(!person.sees("Momentum of both"));
        fill(&mut person, "Mass of Object A", "200 g");
        assert!(!person.sees("Momentum of both"));
        fill(&mut person, "Mass of Object B", "300 g");

        assert!(person.sees("All steps are done"), "at {size}");
        assert!(
            person.sees("this clip agrees with conservation of momentum"),
            "at {size}"
        );
        is_right(&person, size);
        assert!(values(&person, "Lost: ")[0] > 0.03, "at {size}");
        assert!(person.sees("A mass without a ± is taken as exact"));
        fill(&mut person, "± on the mass of Object A", "1 g");
        fill(&mut person, "± on the mass of Object B", "1 g");
        assert!(!person.sees("A mass without a ± is taken as exact"));
        assert!(
            person
                .session()
                .left_out()
                .is_some_and(|told| person.sees(told))
        );
    }
}

/// Followed objects have no ±, so nothing is claimed. The panel needs no mouse.
#[test]
fn followed_objects_get_numbers_but_no_claim_and_keys_are_enough() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in SIZES {
        let mut person = Person::at(size);
        open(&mut person, &clip);
        set_length(&mut person);
        take_guide(&mut person);
        key(&mut person, "Conservation of momentum");
        key(&mut person, "Let the program follow it");
        follow(&mut person, 0);
        key(&mut person, "Next step");
        key(&mut person, "Let the program follow it");
        assert_eq!(person.session().objects().len(), 2);
        follow(&mut person, 1);
        key(&mut person, "Next step");
        for (name, mass) in [("Mass of Object A", "200 g"), ("Mass of Object B", "300 g")] {
            for _ in 0..60 {
                person.press(Key::Tab);
                let is_it = |node: &egui_kittest::kittest::AccessKitNode<'_>| {
                    node.is_focused() && node.label().as_deref() == Some(name)
                };
                if person.window.query_by(is_it).is_some() {
                    break;
                }
            }
            person.type_text(mass);
            person.press(Key::Tab);
        }
        assert!(person.sees("The ± is not known"), "at {size}");
        assert!(person.sees("Mark both objects by hand"));
        assert!(!person.sees("agrees with conservation"));
        for digit in '0'..='9' {
            assert!(!person.sees(&format!("±\u{a0}{digit}")), "at {size}");
        }
        is_right(&person, size);

        key(&mut person, "Leave out one more frame on each side");
        assert_eq!(kept(&person, "apart"), Some(1));
        is_right(&person, size);

        // The way to a ± from here.
        key(&mut person, "Mark Object A by hand instead");
        assert_eq!(person.session().tool(), Some(Tool::Mark));
        mark(&mut person, 0);
        person.press(Key::Escape);
        assert!(has(&person, "Next step"), "at {size}");
        let all = |person: &Person<'_>| {
            let marks = &person.session().project().objects[0].marks;
            marks.len() == FRAMES && marks.values().all(|mark| mark.run.is_some())
        };
        for _ in 0..FRAMES {
            if !all(&person) {
                person.press_with(Modifiers::COMMAND, Key::Z);
            }
        }
        assert!(all(&person), "undo brings the points back, at {size}");
    }
}

/// A whole number that the guide has saved of a collision.
fn kept(person: &Person<'_>, name: &str) -> Option<u64> {
    let guide = &person.session().project().tools["guide"];
    guide["momentum"][name].as_u64()
}

/// The mass of the first object and its ±, as saved.
fn mass(person: &Person<'_>) -> [Option<f64>; 2] {
    let guide = &person.session().project().tools["guide"];
    let masses = guide["momentum"]["masses"].as_object();
    let first = masses.and_then(|masses| masses.values().next());
    ["value", "half"].map(|name| first.and_then(|mass| mass[name].as_f64()))
}

#[test]
fn the_moment_can_be_put_right_undone_and_saved() {
    let folder = tempdir().unwrap();
    let [_, file] = projects(&folder);
    for size in SIZES {
        let mut person = done(&file, size);
        assert!(person.sees("agrees with conservation"), "at {size}");
        press(&mut person, "Show the collision");
        assert!((28..=31).contains(&person.session().frame()));

        // Frames after the bounce are among those before it now.
        person
            .window
            .state_mut()
            .desk
            .session_mut()
            .unwrap()
            .show(36);
        person.look();
        press(&mut person, "They touch in the frame on show");
        assert_eq!(kept(&person, "touch"), Some(36));
        assert!(person.sees("too early to say"), "at {size}");
        assert!(person.sees("part of the collision"), "at {size}");
        assert!(!person.sees("agrees with conservation"));

        let saved = folder.path().join("again.motion");
        save(&mut person, &saved);
        let mut again = Person::at(size);
        open(&mut again, &saved);
        take_guide(&mut again);
        assert!(again.sees("too early to say"), "at {size}");
        press(&mut again, "Find the moment from the points");
        assert!(again.sees("agrees with conservation"), "at {size}");

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("agrees with conservation"), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("Step 5 of 6: Type both masses."), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert!(person.sees("agrees with conservation"), "at {size}");

        // Escape leaves it, with what is typed, and it waits.
        press(&mut person, "Mass of Object B");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("500 g");
        person.press(Key::Escape);
        if person.session().in_hand().is_some() {
            person.press(Key::Escape);
        }
        assert_eq!(person.session().in_hand(), None);
        assert!(!person.sees("Momentum of both"));
        person.click("Guide");
        assert!(person.sees("did not come out the same"), "at {size}");
        assert!(person.sees("The track is tilted"), "at {size}");
        press(&mut person, "Leave the guide");
        assert!(!has(&person, "Guide"));
    }
}

#[test]
fn a_slip_in_a_mass_says_what_to_type() {
    let folder = tempdir().unwrap();
    let [file, _] = projects(&folder);
    let mut person = Person::at(LAPTOP);
    open(&mut person, &file);
    take_guide(&mut person);
    press(&mut person, "Conservation of momentum");
    fill(&mut person, "± on the mass of Object A", "1 g");
    assert!(person.sees("Type the mass itself first."));
    fill(&mut person, "Mass of Object A", "two");
    assert!(person.sees("such as 200 g"));
    fill(&mut person, "Mass of Object A", "200 g");
    assert_eq!(mass(&person), [Some(0.2), Some(0.001)]);
    // Without a unit nobody knows whether it is in grams.
    fill(&mut person, "Mass of Object A", "200");
    assert!(person.sees("Type the unit too, such as 200 g."));
    assert_eq!(mass(&person), [Some(0.2), Some(0.001)]);
    fill(&mut person, "Mass of Object A", "200 g");
    fill(&mut person, "± on the mass of Object A", "1");
    assert!(person.sees("Type the unit too, such as 1 g."));
    fill(&mut person, "± on the mass of Object A", "300 g");
    assert!(person.sees("has to be smaller than the mass"));
    fill(&mut person, "± on the mass of Object A", "");
    assert_eq!(mass(&person), [Some(0.2), Some(0.0)]);
}

/// The result of the mass before must not look like that of what stands in the box.
#[test]
fn there_is_no_result_beside_a_mass_that_cannot_be_read() {
    let folder = tempdir().unwrap();
    let [_, file] = projects(&folder);
    for size in SIZES {
        let mut person = done(&file, size);
        assert!(person.sees("agrees with conservation"), "at {size}");
        assert!(person.sees("A minus sign means the other way"), "at {size}");
        assert!(person.sees("Used are the points from 0.000 s"), "at {size}");
        fill(&mut person, "Mass of Object A", "1,200 g");
        assert!(!person.sees("agrees with conservation"), "at {size}");
        assert!(!person.sees("Momentum of both"), "at {size}");
        assert!(person.sees("so there is no result yet"), "at {size}");
        assert!(person.sees("Step 5 of 6: Type both masses."), "at {size}");
        fill(&mut person, "Mass of Object A", "200 g");
        assert!(person.sees("agrees with conservation"), "at {size}");
    }
}

/// A frame near the end leaves too few points after it.
#[test]
fn a_moment_near_the_end_is_not_the_last_step() {
    let folder = tempdir().unwrap();
    let [_, file] = projects(&folder);
    for size in SIZES {
        let mut person = done(&file, size);
        person
            .window
            .state_mut()
            .desk
            .session_mut()
            .unwrap()
            .show(56);
        person.look();
        press(&mut person, "They touch in the frame on show");
        assert!(person.sees("Step 6 of 6: Find the moment"), "at {size}");
        assert!(person.sees("too few points after"), "at {size}");
        assert!(!person.sees("Momentum of both"), "at {size}");
        press(&mut person, "Find the moment from the points");
        assert!(person.sees("agrees with conservation"), "at {size}");
    }
}

/// A file can hold any number. None may stop the program or make a result.
#[test]
fn damaged_numbers_in_a_file_are_refused() {
    let folder = tempdir().unwrap();
    let [_, file] = projects(&folder);
    let mut person = done(&file, LAPTOP);
    save(&mut person, &file);
    let whole = Project::open(&file).unwrap();
    // What is changed, and to what.
    let numbers = [
        ("value", -0.2),
        ("value", 0.0),
        ("value", 1e12),
        ("half", 0.2),
        ("half", -1.0),
        ("touch", -1.0),
        ("touch", 4e9),
        ("apart", 4e9),
        ("newer", 1.0),
    ];
    for (name, number) in numbers {
        let mut broken = whole.clone();
        let guide = Arc::make_mut(broken.tools.get_mut("guide").unwrap());
        let momentum = &mut guide["momentum"];
        match name {
            "value" | "half" => {
                let masses = momentum["masses"].as_object_mut().unwrap();
                masses.values_mut().next().unwrap()[name] = number.into();
            }
            _ => momentum[name] = (number as i64).into(),
        }
        let wrong = Arc::new(guide.clone());
        let path = folder.path().join("broken.motion");
        broken.save(&path).unwrap();
        let mut person = Person::at(LAPTOP_AT_200);
        open(&mut person, &path);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("practical");
        person.press(Key::Enter);
        assert!(!person.sees("Momentum of both"), "{name}: {number}");
        assert!(!has(&person, "Mass of Object A"), "{name}: {number}");
        // What cannot be read is not written over.
        assert_eq!(person.session().project().tools["guide"], wrong);
    }
}
