//! A person who measures a collision.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Role, TouchPhase, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;
use tempfile::tempdir;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::Project;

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

/// The masses saved in the project, in kilograms.
fn masses(person: &Person<'_>) -> Vec<Measured> {
    #[derive(Default, Deserialize)]
    struct Kept {
        masses: BTreeMap<u32, Measured>,
    }
    let kept: Kept = person.session().part("collisions").unwrap();
    kept.masses.into_values().collect()
}

fn follow_both(person: &mut Person<'_>, clip: &Path) {
    person.drop_file(clip);
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(places(0.0)[0]);
    person.wait("tracking to end", |p| p.is_tracked());
    person.click("Add another object");
    person.click_the_circle_at(places(0.0)[1]);
    person.wait("tracking to end", |p| p.is_tracked());
}

/// Find the tool by what it is for, and type both masses. The first box is ready for it.
fn weigh_both(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("momentum");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("collisions"));
    assert!(person.sees("Type the mass of each object"));
    person.type_text("200 g");
    person.press(Key::Tab);
    person.type_text("300 g");
    person.press(Key::Enter);
}

/// The numbers after these words, in the order that they are shown.
fn numbers(person: &Person<'_>, words: &str) -> Vec<f64> {
    let labels = person.window.query_all_by(|node| {
        let text = node.value().unwrap_or_default();
        // Each line of it is a node as well.
        node.role() == Role::Label
            && text.starts_with(words)
            && (text.contains('±') || text.contains("unknown"))
    });
    let number = |text: String| -> f64 {
        let text = text[words.len()..]
            .trim_start_matches('(')
            .replace('−', "-");
        let value: f64 = text[..text.find(' ').unwrap()].parse().unwrap();
        // As in (1.2 ± 0.3) × 10⁻⁴.
        let power = text.split_once("× 10").map_or("0".into(), |(_, power)| {
            let digits = power.chars().map_while(|c| match c {
                '⁻' => Some('-'),
                c => "⁰¹²³⁴⁵⁶⁷⁸⁹"
                    .chars()
                    .zip('0'..='9')
                    .find_map(|(up, digit)| (up == c).then_some(digit)),
            });
            digits.collect::<String>()
        });
        value * 10f64.powi(power.parse().unwrap())
    };
    let texts = labels.map(|label| label.accesskit_node().value().unwrap());
    texts.map(number).collect()
}

/// Turn the wheel over the panel until all of this can be seen.
fn reach(person: &mut Person<'_>, name: &str) {
    let panel = person.window.ctx.content_rect();
    let over = panel.right_center() - vec2(40.0, 0.0);
    person.window.event(Event::PointerMoved(over));
    for _ in 0..80 {
        let rect = person.window.get_by_label(name).rect();
        let lowest = panel.bottom() - 90.0;
        if rect.top() > 60.0 && rect.bottom() < lowest {
            return;
        }
        let down = if rect.bottom() >= lowest { -40.0 } else { 40.0 };
        person.window.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, down),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        person.look();
    }
    panic!("{name} cannot be reached");
}

#[test]
fn momentum_before_and_after_is_measured() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        follow_both(&mut person, &clip);
        weigh_both(&mut person);
        assert!(person.sees("The uncertainty is not known, because neighbouring points"));
        // Every number says so too, on one line where there is room for it.
        let unknown = person.window.query_all_by(|node| {
            let text = node.value().unwrap_or_default();
            node.role() == Role::Label && text.ends_with("(±\u{a0}unknown)")
        });
        let heights: Vec<f32> = unknown.map(|number| number.rect().height()).collect();
        assert!(heights.len() >= 9, "{heights:?} at {size}");
        if size == LAPTOP {
            let short = heights.iter().filter(|height| **height < 25.0).count();
            assert!(short >= 7, "{heights:?}");
        }
        // So nothing is said about whether anything was kept.
        assert!(!person.sees("agree within") && !person.sees(" ± "));
        assert!(person.sees("friction or a sloping bench"));
        let (before, after) = (numbers(&person, "Before: "), numbers(&person, "After: "));
        println!("before {before:?}, after {after:?}");
        for (found, real) in [
            (before[0], 0.08),
            (after[0], 0.08),
            (before[1], 0.0),
            (after[1], 0.0),
            (before[2], 0.124),
            (after[2], 0.0817),
        ] {
            assert!((found - real).abs() < 0.004, "{found} {real}");
        }

        reach(&mut person, "Leave out one more frame on each side");
        person.click("Leave out one more frame on each side");
        assert!(person.sees("Total momentum along x"));
        reach(&mut person, "Find the frames again");
        person.press_with(Modifiers::COMMAND, Key::Z);
        let again = "Find the frames again";
        assert!(person.window.query_by_label(again).is_none());
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("Type the mass of each object"));
        assert_eq!(masses(&person), [Measured::new(0.2, 0.0)]);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert!(person.sees("Total momentum along x"));
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        person.find("What to draw");
    }
}

#[test]
fn a_collision_is_saved_and_opened_again() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    weigh_both(&mut person);
    person.press(Key::Home);
    (0..3).for_each(|_| person.press_with(Modifiers::SHIFT, Key::ArrowRight));
    (0..5).for_each(|_| person.press(Key::ArrowRight));
    assert_eq!(person.session().frame(), 35);
    reach(&mut person, "They touch in the frame on show");
    person.click("They touch in the frame on show");
    // Points after the bounce are among those before it now.
    let wrong = numbers(&person, "Before: ");
    assert!((wrong[2] - 0.124).abs() > 0.004, "{wrong:?}");
    assert!(person.sees("The frames used before the contact reach into it"));

    let file = folder.path().join("balls.motion");
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, &file);
    person.wait("saving", |p| !p.session().is_unsaved());
    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    person.click("Tools");
    person.type_text("collision");
    person.press(Key::Enter);
    assert_eq!(numbers(&person, "Before: "), wrong);
    reach(&mut person, "Find the frames again");
    person.click("Find the frames again");
    let right = numbers(&person, "Before: ");
    assert!((right[2] - 0.124).abs() < 0.004, "{right:?}");
    assert!(!person.sees("reach into it"));
}

/// The same places as if somebody had put them all there.
#[test]
fn points_by_hand_tell_whether_momentum_was_kept() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    weigh_both(&mut person);
    let file = folder.path().join("balls.motion");
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, &file);
    person.wait("saving", |p| !p.session().is_unsaved());
    let mut project = Project::open(&file).unwrap();
    let marks = project.objects.iter_mut().map(|object| &mut object.marks);
    for mark in marks.flat_map(|marks| marks.values_mut()) {
        mark.run = None;
        mark.cov = Cov2::round(0.5);
    }
    project.save(&file).unwrap();
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        person.drop_file(&file);
        person.wait("the project to open", |p| p.shows_video());
        person.click("Tools");
        person.type_text("momentum");
        person.press(Key::Enter);
        assert!(person.sees("Momentum before and after agree"));
        assert!(person.sees("Kinetic energy changed by more than"));
        assert!(person.sees("± allows for small errors in placing the points"));
        assert!(!person.sees("uncertainty is not known"));
        reach(&mut person, "Leave out one more frame on each side");
    }
}

#[test]
fn a_mass_that_is_not_clear_is_asked_for_again() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    weigh_both(&mut person);
    person.click("Mass of Object A");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("250");
    // No result for a mass that is no longer in the box.
    assert!(person.sees("such as 200 g or 0.2 kg"));
    assert!(!person.sees("Total momentum along x"));
    person.type_text(" g ± 2 g");
    assert!(!person.sees("such as 200 g or 0.2 kg"));
    assert!(person.sees("Total momentum along x"));
    let [mass, other] = masses(&person)[..] else {
        panic!("two masses");
    };
    assert_eq!(other, Measured::new(0.3, 0.0));
    assert!((mass.value - 0.25).abs() < 1e-12 && (1.96 * mass.sigma - 0.002).abs() < 1e-12);
}

#[test]
fn with_one_object_it_says_what_to_do() {
    let mut person = Person::at(LAPTOP_AT_200);
    person::sample::graph_the_sample(&mut person);
    person.click("Tools");
    person.type_text("collision");
    person.press(Key::Enter);
    assert!(person.sees("needs two objects with points"));
    // The button that it speaks of is still there.
    person.click("Close");
    person.find("Add another object");
}
