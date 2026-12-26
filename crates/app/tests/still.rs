//! The picture stays where it is while something is drawn on it.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Aim, Tool};
use tracker_app::native::RULE;
use tracker_core::geom::Point;

const FROM: Point = Point { x: 300.0, y: 100.0 };
const TO: Point = Point { x: 330.0, y: 140.0 };

/// Go to where a drag draws a line, a circle or a tape.
fn person_with<'a>(what: &str, size: Vec2) -> Person<'a> {
    let mut person = Person::at(size);
    if what == "tape" {
        graph_the_sample(&mut person);
        person.click("Tools");
        person.type_text("ruler");
        person.press(Key::Enter);
        assert_eq!(person.session().aim(), Aim::InHand);
        return person;
    }
    open_sample(&mut person);
    if what == "circle" {
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
        assert_eq!(person.session().aim(), Aim::Object(Tool::Follow));
    }
    person
}

/// All of this between one drawing and the next.
fn send(person: &mut Person<'_>, events: impl IntoIterator<Item = Event>) {
    person.window.input_mut().events.extend(events);
    person.window.step();
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// A message above the video that takes several lines.
fn fail_to_save(person: &mut Person<'_>) {
    let told = "The project could not be saved in this folder. ".repeat(10);
    person.window.state_mut().desk.problem = Some(told);
}

/// Even if the words above it come as the button goes down.
#[test]
fn the_picture_stays_while_the_button_is_down() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for what in ["line", "circle", "tape"] {
            let mut person = person_with(what, size);
            let (start, end) = (person.on_screen(FROM), person.on_screen(TO));
            send(&mut person, [Event::PointerMoved(start)]);
            fail_to_save(&mut person);
            for events in [
                vec![button(start, true)],
                vec![Event::PointerMoved(start.lerp(end, 0.5))],
                vec![Event::PointerMoved(end), button(end, false)],
            ] {
                send(&mut person, events);
                assert_eq!(person.on_screen(FROM), start, "{what} at {size}");
            }
            person.look();
            assert_ne!(person.on_screen(FROM), start, "{what} at {size}");
        }
    }
}

/// A save goes on while the user does, and can fail at any moment.
#[test]
fn a_long_message_during_a_drag_moves_nothing_that_is_drawn() {
    let is_near = |a: Point, b: Point| a.distance(b) < 0.01;
    for size in [LAPTOP_AT_200, LAPTOP] {
        for what in ["line", "circle"] {
            let mut person = person_with(what, size);
            let (start, end) = (person.on_screen(FROM), person.on_screen(TO));
            send(&mut person, [Event::PointerMoved(start)]);
            send(&mut person, [button(start, true)]);
            send(&mut person, [Event::PointerMoved(start.lerp(end, 0.5))]);
            fail_to_save(&mut person);
            person.window.run_steps(2);
            send(&mut person, [Event::PointerMoved(end)]);
            if what == "circle" {
                let (middle, radius) = person.session().circle().expect("a circle");
                assert!(is_near(middle, FROM), "{middle:?} at {size}");
                let by = radius - FROM.distance(TO);
                assert!(by.abs() < 0.01, "{radius} at {size}");
                continue;
            }
            send(&mut person, [button(end, false)]);
            person.look();
            let (a, b) = person.session().line().expect("a line");
            assert!(is_near(a, FROM) && is_near(b, TO), "{a:?} {b:?} at {size}");
        }
    }
}
