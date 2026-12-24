//! Drags on the video that are given up before the button is let go.

use super::*;
use eframe::egui::{Event, PointerButton, Pos2};
use tracker_core::project::Project;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Escape,
    /// The other button goes down and up while the first stays down.
    Within,
    /// The first button is let go before the other.
    Across,
    /// Nobody hears that the other button is let go.
    Lost,
    /// Another window comes to the front.
    Window,
}

const WAYS: [Way; 5] = [
    Way::Escape,
    Way::Within,
    Way::Across,
    Way::Lost,
    Way::Window,
];

type State = (Project, [Option<&'static str>; 2], Option<(Point, Point)>);

/// Everything that a drag could change.
fn state(person: &Person<'_>) -> State {
    let session = person.session();
    let project = session.project().clone();
    let steps = [session.can_undo(), session.can_redo()];
    (project, steps, session.line())
}

/// Press, move, give it up, and move on before every button is up. Another frame is
/// gone to on the way.
fn give_up(person: &mut Person<'_>, way: Way, from: Pos2, to: Pos2) {
    let (first, other) = (PointerButton::Primary, PointerButton::Secondary);
    person.press_at(from);
    move_to(person, from.lerp(to, 0.5));
    person.press(Key::ArrowRight);
    move_to(person, to);
    match way {
        Way::Escape => person.press(Key::Escape),
        Way::Window => person.window.event(Event::WindowFocused(false)),
        _ => person.press_with_button(other, to, true),
    }
    let end = to.lerp(from, 0.3);
    move_to(person, end);
    match way {
        Way::Escape | Way::Window | Way::Lost => {
            person.press_with_button(first, end, false);
        }
        Way::Within => {
            person.press_with_button(other, end, false);
            move_to(person, to);
            person.press_with_button(first, to, false);
        }
        Way::Across => {
            person.press_with_button(first, end, false);
            person.press_with_button(other, end, false);
        }
    }
    person.look();
}

fn move_to(person: &mut Person<'_>, to: Pos2) {
    person.window.event(Event::PointerMoved(to));
    person.window.step();
}

fn take_tape(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("ruler");
    person.press(Key::Enter);
    assert_eq!(person.session().aim(), Aim::InHand);
}

#[test]
fn a_tape_that_is_given_up_leaves_nothing() {
    for way in WAYS {
        let mut person = Person::at(LAPTOP);
        graph_the_sample(&mut person);
        take_tape(&mut person);
        let before = state(&person);
        let (from, to) = (person.on_screen(RULE.0), person.on_screen(RULE.1));
        give_up(&mut person, way, from, to);
        assert_eq!(state(&person), before, "{way:?}");
        // Escape puts the tool away, as it does at any other time.
        assert_eq!(person.session().in_hand().is_none(), way == Way::Escape);
        if way == Way::Escape {
            take_tape(&mut person);
        }
        person.drag(from, to);
        assert_eq!(person.session().tool_columns().len(), 1, "{way:?}");
    }
}

#[test]
fn a_line_that_is_given_up_leaves_the_one_before() {
    for way in WAYS {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        let elsewhere = [Point::new(200.0, 100.0), Point::new(300.0, 60.0)];
        let [from, to] = elsewhere.map(|at| person.on_screen(at));
        // With no line, with one that has no length yet, and with one in use.
        let none = state(&person);
        give_up(&mut person, way, from, to);
        assert_eq!(state(&person), none, "{way:?}");
        person.drag_on_video(RULE.0, RULE.1);
        let drawn = state(&person);
        assert_ne!(drawn, none);
        give_up(&mut person, way, from, to);
        assert_eq!(state(&person), drawn, "{way:?}");
        person.click("Length");
        person.type_text("1");
        person.press(Key::Enter);
        person.click("Step: Length, done");
        let in_use = state(&person);
        assert_ne!(in_use, drawn);
        give_up(&mut person, way, from, to);
        assert_eq!(state(&person), in_use, "{way:?}");
    }
}

#[test]
fn a_handle_goes_back_when_its_drag_is_given_up() {
    for way in WAYS {
        let mut person = Person::at(LAPTOP);
        graph_the_sample(&mut person);
        // Something that can be done again.
        let zero = person.find("Zero point");
        person.drag(zero, zero + Vec2::new(-30.0, -30.0));
        person.click("Undo");
        assert!(person.session().can_redo().is_some());
        for name in ["Zero point", "Direction of the axes"] {
            let (before, from) = (state(&person), person.find(name));
            give_up(&mut person, way, from, from + Vec2::new(50.0, -40.0));
            assert_eq!(state(&person), before, "{name}, {way:?}");
        }
        person.click("Step: Length, done");
        let (before, from) = (state(&person), person.find("Second end of the line"));
        give_up(&mut person, way, from, from + Vec2::new(50.0, -40.0));
        assert_eq!(state(&person), before, "{way:?}");
    }
}

/// What the arrow keys did just before is not a part of the drag.
#[test]
fn a_nudge_stays_when_the_drag_after_it_is_given_up() {
    for way in WAYS {
        let mut person = Person::at(LAPTOP);
        graph_the_sample(&mut person);
        take_tape(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        let drawn = state(&person);
        person.tab_to("Tape 1, second end");
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        let nudged = state(&person);
        assert_ne!(nudged, drawn);
        let from = person.find("Tape 1, second end");
        give_up(&mut person, way, from, from + Vec2::new(50.0, -40.0));
        assert_eq!(state(&person), nudged, "{way:?}");
    }
}

/// The first end was there before the drag that is given up.
#[test]
fn the_first_end_of_a_tape_stays_when_a_drag_is_given_up() {
    for way in WAYS.into_iter().filter(|way| *way != Way::Escape) {
        let mut person = Person::at(LAPTOP);
        graph_the_sample(&mut person);
        take_tape(&mut person);
        person.click_on_video(RULE.0);
        assert!(person.sees("Click the other end."));
        let elsewhere = [Point::new(200.0, 100.0), Point::new(300.0, 60.0)];
        let [from, to] = elsewhere.map(|at| person.on_screen(at));
        give_up(&mut person, way, from, to);
        assert!(person.sees("Click the other end."), "{way:?}");
        assert!(person.session().tool_columns().is_empty(), "{way:?}");
        person.click_on_video(RULE.1);
        let value = person.session().tool_columns()[0].value(0).unwrap();
        assert!((value.value() - 1.0).abs() < 0.02, "{value:?}, {way:?}");
    }
}

/// Another window opens under a right click, and takes the release.
#[test]
fn a_lost_release_of_the_other_button_does_not_stop_the_clicks() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let at = person.on_screen(RULE.0);
    move_to(&mut person, at);
    person.press_with_button(PointerButton::Secondary, at, true);
    person.window.event(Event::WindowFocused(false));
    person.window.step();
    person.window.event(Event::WindowFocused(true));
    person.window.step();
    person.click_on_video(RULE.0);
    assert!(person.sees("Click the other end."));
}

/// The button may hardly have moved. What is left of the press is then not a click.
#[test]
fn a_press_that_is_given_up_is_not_a_click() {
    for way in WAYS {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        let at = person.on_screen(RULE.0);
        give_up(&mut person, way, at, at);
        assert!(!person.sees("Click the other end."), "{way:?}");
        person.click_on_video(RULE.0);
        assert!(person.sees("Click the other end."), "{way:?}");
        // The first end stays when the second is given up.
        let to = person.on_screen(RULE.1);
        give_up(&mut person, way, to, to);
        assert!(person.sees("Click the other end."), "{way:?}");
        person.click_on_video(RULE.1);
        let line = person.session().line();
        let is_right =
            |(a, b): (Point, Point)| a.distance(RULE.0) < 1.0 && b.distance(RULE.1) < 1.0;
        assert!(line.is_some_and(is_right), "{line:?}, {way:?}");
    }
}
