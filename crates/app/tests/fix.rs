//! A person who puts right a point that is out of place.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::Aim;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::Mark;

const UNDO: (Modifiers, Key) = (Modifiers::COMMAND, Key::Z);

fn mark(person: &Person<'_>, frame: usize) -> Mark {
    person.session().object().marks[&frame]
}

fn graphed(size: eframe::egui::Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    graph_the_sample(&mut person);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    person
}

fn click_on_point(person: &mut Person<'_>, frame: usize) {
    let at = mark(person, frame).pixel;
    person.click_on_video(at);
    assert_eq!(person.session().frame(), frame);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
}

/// What a screen reader says of the point that can be moved.
fn said(person: &Person<'_>) -> String {
    let node = person.window.get_by_label_contains("Point in this frame.");
    node.accesskit_node().label().unwrap_or_default()
}

fn is_by_hand(mark: Mark) -> bool {
    mark.run.is_none() && mark.cov == Cov2::round(0.5)
}

#[test]
fn a_click_on_a_point_goes_to_its_frame_and_the_arrows_then_move_it() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graphed(size);
        // The arrows go through the frames until a point has been chosen.
        person.press(Key::Home);
        person.press(Key::ArrowRight);
        assert_eq!(person.session().frame(), 1);
        click_on_point(&mut person, 30);
        let before = mark(&person, 30);
        assert!(before.run.is_some(), "going there changes nothing");
        person.press(Key::ArrowRight);
        person.press(Key::ArrowUp);
        person.press_with(Modifiers::SHIFT, Key::ArrowRight);
        assert_eq!(person.session().frame(), 30);
        let after = mark(&person, 30);
        assert!(after.pixel.distance(before.pixel + Point::new(11.0, -1.0)) < 1e-3);
        assert!(is_by_hand(after), "{after:?}");

        // Closer up a step is finer, and looks the same.
        person.press(Key::Plus);
        person.press(Key::Plus);
        person.press(Key::ArrowDown);
        let finer = mark(&person, 30).pixel.y - after.pixel.y;
        assert!((finer - 1.0 / 1.25 / 1.25).abs() < 1e-3, "{finer}");

        // All of it at once, and then the frames again.
        person.press_with(UNDO.0, UNDO.1);
        assert_eq!(mark(&person, 30), before);
        assert_eq!(person.session().aim(), Aim::Nothing);
        person.press(Key::Escape);
        person.press(Key::ArrowRight);
        assert_eq!(person.session().frame(), 31);
        assert_eq!(mark(&person, 30), before);
    }
}

#[test]
fn a_point_is_dragged_at_any_zoom_and_undone_at_once() {
    for (size, lines) in [(LAPTOP_AT_200, 0), (LAPTOP, 0), (LAPTOP, 6)] {
        let mut person = graphed(size);
        click_on_point(&mut person, 24);
        for _ in 0..lines {
            person.press(Key::Plus);
        }
        let before = mark(&person, 24);
        let by = if lines > 0 { 6.25 } else { 40.5 };
        let to = before.pixel + Point::new(by, -by);
        // Not quite on the middle of it, which must not matter.
        let off = vec2(3.0, -2.0);
        let (from, end) = (person.on_screen(before.pixel), person.on_screen(to));
        person.drag(from + off, end + off);
        let after = mark(&person, 24);
        assert!(
            after.pixel.distance(to) < 0.01,
            "{:?} not {to:?}",
            after.pixel
        );
        assert!(is_by_hand(after));
        assert_eq!(person.session().frame(), 24);
        // The rest is as it was, and only this step is undone.
        assert!(mark(&person, 23).run.is_some());
        person.press_with(UNDO.0, UNDO.1);
        assert_eq!(mark(&person, 24), before);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(mark(&person, 24), after);
        assert!(person.session().is_unsaved());
    }
}

/// The handle for zero is on top of it.
#[test]
fn the_first_point_can_be_moved_too() {
    let mut person = graphed(LAPTOP);
    click_on_point(&mut person, 0);
    let before = mark(&person, 0);
    let to = before.pixel + Point::new(20.0, 15.0);
    person.drag_on_video(before.pixel, to);
    assert!(mark(&person, 0).pixel.distance(to) < 0.01);
    assert_eq!(person.session().project().calibration.origin, None);

    // A click beside the points lets go of it, and the handle works again.
    person.click_on_video(Point::new(600.0, 40.0));
    person.drag_on_video(to, to + Point::new(30.0, 0.0));
    assert!(mark(&person, 0).pixel.distance(to) < 0.01);
    assert!(person.session().project().calibration.origin.is_some());
}

/// No mouse at all.
#[test]
fn the_keyboard_reaches_the_point_and_hears_its_numbers() {
    let mut person = graphed(LAPTOP);
    person.press(Key::Home);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    person.tab_to("Point in this frame");
    let before = mark(&person, 0);
    person.press(Key::PageDown);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    let next = mark(&person, 1);
    let words = said(&person);
    for part in ["t = 0.022 s", "x = ", "y = ", "speed = ", " ± ", " m s⁻¹"] {
        assert!(words.contains(part), "{words}");
    }
    assert!(person.sees("This point can be moved."));
    person.press(Key::ArrowLeft);
    assert_eq!(mark(&person, 0), before);
    let by = mark(&person, 1).pixel.distance(next.pixel);
    assert!((by - 1.0).abs() < 1e-3, "{by}");
    assert_ne!(said(&person), words);
    // The point may go away under it.
    person.press(Key::Delete);
    assert!(!person.session().object().marks.contains_key(&1));
    person.press(Key::ArrowRight);
    assert_eq!(person.session().frame(), 2);
}

#[test]
fn while_marking_a_drag_moves_the_point_and_a_button_says_it_stood_still() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Skip");
        person.click("Mark by hand");
        let at = Point::new(300.0, 200.0);
        person.click_on_video(at);
        let ready = |p: &Person<'_>| p.window.state().is_up_to_date();
        person.wait("the next picture", ready);
        person.click("Not moved");
        let words = person.window.get_by_label("Click where the object is now.");
        let height = words.rect().height();
        assert!(
            height < 28.0,
            "it takes two lines, {height} high, at {size}"
        );
        person.wait("the next picture", ready);
        person.press(Key::S);
        person.wait("the next picture", ready);
        let every = person.session().every();
        for frame in [0, every, 2 * every] {
            assert_eq!(mark(&person, frame).pixel, mark(&person, 0).pixel);
        }
        assert_eq!(person.session().frame(), 3 * every);

        person.press(Key::Backspace);
        person.wait("the picture before", ready);
        let to = at + Point::new(60.0, 30.0);
        person.drag_on_video(at, to);
        assert!(mark(&person, 2 * every).pixel.distance(to) < 0.01);
        assert_eq!(
            person.session().frame(),
            2 * every,
            "it stays to be looked at"
        );
        assert_eq!(person.session().object().marks.len(), 3);
        person.press_with(UNDO.0, UNDO.1);
        assert!(mark(&person, 2 * every).pixel.distance(at) < 0.01);
        // A click still puts it again and moves on.
        person.click_on_video(at + Point::new(2.0, 0.0));
        assert_eq!(person.session().frame(), 3 * every);
    }
}
