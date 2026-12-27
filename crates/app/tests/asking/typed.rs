//! A click on the object right after the length was typed. It takes the length, and asks.

use super::*;
use tracker_app::model::Step;

const FROM: Point = Point { x: 40.0, y: 200.0 };
const TO: Point = Point { x: 240.0, y: 200.0 };

/// With a line drawn, and this in the box for its length.
fn typed<'a>(size: Vec2, text: &str) -> (Person<'a>, Held) {
    let held = Held::new();
    let mut person = Person::in_steps(STEP, size, Box::new(held.clone()));
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(FROM, TO);
    if !text.is_empty() {
        person.type_text(text);
    }
    (person, held)
}

/// However sure the program is, nobody has seen the circle yet.
#[test]
fn the_click_only_asks_and_a_double_click_does_no_more() {
    for size in SIZES {
        for guess in [
            Guess::Clear(object(HERE, 15.0)),
            Guess::Far(object(HERE, 15.0)),
        ] {
            let (mut person, held) = typed(size, "30 cm");
            let at = person.on_screen(HERE);
            move_to(&mut person, at);
            pass(&mut person, 1.0);
            assert!(held.looks().is_empty(), "the length comes first");
            quick_click(&mut person, at);
            quick_click(&mut person, at);
            pass(&mut person, 0.2);
            assert_eq!(person.on_screen(HERE), at, "it moved at {size}");
            held.answer(guess);
            pass(&mut person, 0.1);
            quick_click(&mut person, at);
            pass(&mut person, 1.0);
            assert!(held.followed().is_empty(), "at {size}");
            assert_eq!(aim(&person), Aim::Outline, "at {size}");
            assert!(person.session().is_done(Step::Length));

            assert_eq!(person.on_screen(HERE), at, "it moved at {size}");
            quick_click(&mut person, at);
            assert_eq!(held.followed().len(), 1, "at {size}");
        }
    }
}

#[test]
fn the_question_and_then_the_length_can_be_undone() {
    let (mut person, held) = typed(LAPTOP, "1");
    person.click_on_video(HERE);
    held.answer(Guess::Clear(object(HERE, 15.0)));
    pass(&mut person, 1.0);
    assert_eq!(aim(&person), Aim::Outline);
    person.click("Undo");
    assert_eq!(aim(&person), Aim::Object(Tool::Follow));
    person.click("Undo");
    assert_eq!(aim(&person), Aim::Length);
    assert!(!person.session().is_done(Step::Length));
}

/// The box says what is wrong with it, so it has to stay.
#[test]
fn a_length_that_cannot_be_read_is_not_taken() {
    for text in ["1,000", "0", "long"] {
        let (mut person, held) = typed(LAPTOP, text);
        person.click_on_video(HERE);
        pass(&mut person, 1.0);
        assert_eq!(aim(&person), Aim::Length, "{text}");
        assert!(held.looks().is_empty(), "{text}");
        // What is typed next replaces it.
        person.type_text("2");
        assert_eq!(person.session().length_text, "2");
        person.click_on_video(HERE);
        assert!(person.session().is_done(Step::Length));
    }
}

/// Without a number, or with a drag, it is still about the line.
#[test]
fn a_line_can_still_be_drawn_again() {
    let up = Point::new(0.0, -120.0);
    let is_near =
        |(a, b): (Point, Point), (c, d): (Point, Point)| a.distance(c) < 1.0 && b.distance(d) < 1.0;
    let (mut person, _) = typed(LAPTOP, "");
    person.click_on_video(FROM + up);
    person.click_on_video(TO + up);
    assert_eq!(aim(&person), Aim::Length);
    let line = person.session().line().unwrap();
    assert!(is_near(line, (FROM + up, TO + up)), "{line:?}");

    let (mut person, _) = typed(LAPTOP, "1");
    person.drag_on_video(FROM + up, TO + up);
    assert_eq!(aim(&person), Aim::Length);
    assert!(!person.session().is_done(Step::Length));
    let line = person.session().line().unwrap();
    assert!(is_near(line, (FROM + up, TO + up)), "{line:?}");
}

/// The number in the box may then be the one of the line before.
#[test]
fn a_length_that_is_changed_later_needs_enter() {
    let (mut person, held) = typed(LAPTOP, "1");
    person.press(Key::Enter);
    person.click("Step: Length, done");
    let up = Point::new(0.0, -120.0);
    person.drag_on_video(FROM + up, TO + up);
    assert_eq!(person.session().length_text, "1");
    // The pointer rested on the video after Enter.
    let before = held.looks().len();
    person.click_on_video(HERE);
    pass(&mut person, 1.0);
    assert_eq!(aim(&person), Aim::Length);
    assert_eq!(held.looks().len(), before);
}

/// It is meant for the menu.
#[test]
fn a_click_that_closes_the_menu_of_units_takes_no_length() {
    let (mut person, held) = typed(LAPTOP, "1");
    person.click("Unit of length");
    person.click_on_video(HERE);
    pass(&mut person, 1.0);
    assert_eq!(aim(&person), Aim::Length);
    assert!(held.looks().is_empty());
    assert!(!person.session().is_done(Step::Length));
}

/// The click was meant for the object, but the length was not typed yet. The line used to be
/// gone, and undo did not bring it back.
#[test]
fn a_click_on_the_object_before_the_length_does_not_lose_the_line() {
    for size in SIZES {
        for way_back in ["Escape", "a second click"] {
            let (mut person, _) = typed(size, "");
            let before = person.session().line();
            assert!(before.is_some());
            person.click_on_video(HERE);
            assert!(person.sees("Did you mean the object?"), "at {size}");
            if way_back == "Escape" {
                person.press(Key::Escape);
            } else {
                person.click_on_video(HERE);
            }
            assert_eq!(person.session().line(), before, "{way_back} at {size}");
            // The keyboard is back in the box.
            person.type_text("1");
            person.press(Key::Enter);
            assert!(
                person.session().is_done(Step::Length),
                "{way_back} at {size}"
            );
        }
    }
}
