//! What the user gave is told beside every result, right or wrong.

use super::*;

const NORMAL: &str = "Filmed at normal speed";

/// Room to drag along the tape, in points.
const LEAST_TAPE: f32 = 150.0;

/// The sample, with this typed for its rule of one metre.
fn graph_with(size: Vec2, length: &str) -> Person<'static> {
    let mut person = Person::at(size);
    open_sample(&mut person);
    // Nothing rests on them yet. Without the room for each speed there is the list.
    let is_asked = |name| person.window.query_by_label(name).is_some();
    assert!(is_asked("Not slow motion") || is_asked("Slow motion?"));
    assert!(person.window.query_by_label("No length given").is_none());
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text(length);
    person.press(Key::Enter);
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    person
}

fn width(person: &Person<'_>, name: &str) -> f32 {
    person.window.get_by_label(name).rect().width()
}

/// Nothing depends on what comes out, so the words give nothing away. The unit is the
/// one that was typed, as a wrong one is what this should show.
#[test]
fn the_length_and_the_speed_are_told_whatever_comes_out() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for (typed, told) in [
            ("1", "Your line is 1 m"),
            ("100", "Your line is 100 m"),
            ("100 cm", "Your line is 100 cm"),
            ("7 mm", "Your line is 7 mm"),
        ] {
            let mut person = graph_with(size, typed);
            assert!(person.did.len() <= MOST_ACTIONS);
            let (length, speed) = (person.find(told), person.find(NORMAL));
            assert!((length.y - speed.y).abs() < 1.0, "at {size} for {typed}");
            let tape = width(&person, "Frame");
            println!("tape at {size} for {typed}: {tape}");
            assert!(tape >= LEAST_TAPE, "{tape} at {size} for {typed}");
            // They stay where they are.
            person.click("Parabola");
            person.find(told);
            person.find(NORMAL);
        }
    }
}

/// Half of a small screen with larger text, and the smallest window there can be.
#[test]
fn a_narrow_window_has_fewer_words_and_keeps_the_tape() {
    let (half, smallest) = (Vec2::new(546.0, 614.0), Vec2::new(480.0, 320.0));
    let told = "Your line is 100 cm";
    let wide = graph_with(LAPTOP, "100 cm");
    for (size, least) in [(half, LEAST_TAPE), (smallest, 80.0)] {
        let person = graph_with(size, "100 cm");
        for name in [told, NORMAL] {
            // Its name is in full, but not what is written on it.
            person.find(name);
            assert!(width(&person, name) < 0.8 * width(&wide, name), "{name}");
        }
        let tape = width(&person, "Frame");
        println!("tape at {size}: {tape}");
        assert!(tape >= least, "{tape} at {size}");
    }
}

#[test]
fn a_length_is_changed_from_beside_the_result() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graph_with(size, "100");
        person.click("Your line is 100 m");
        assert_eq!(person.session().step(), Step::Length);
        person.click("Length");
        person.type_text("1");
        person.press(Key::Enter);
        assert_eq!(person.session().step(), Step::Graph);
        person.find("Your line is 1 m");
        assert_graph_is_right(&person);
    }
}

#[test]
fn a_length_that_was_skipped_can_still_be_given() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    person.click("No length given");
    assert_eq!(person.session().aim(), Aim::Length);
}

#[test]
fn the_speed_is_changed_from_beside_the_result() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graph_with(size, "1");
        person.click(NORMAL);
        person.click("240");
        assert_eq!(person.session().project().filmed_at, Some(240.0));
        person.find("Filmed at 240/s");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project().filmed_at, None);
        person.find(NORMAL);
    }
}

#[test]
fn both_can_be_reached_with_the_keyboard() {
    let mut person = graph_with(LAPTOP, "100");
    person.tab_to(NORMAL);
    person.press(Key::Space);
    person.find("Not slow motion");
    person.press(Key::Escape);
    person.tab_to("Your line is 100 m");
    person.press(Key::Space);
    assert_eq!(person.session().step(), Step::Length);
}
