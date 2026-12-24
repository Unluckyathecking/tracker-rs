//! What the user gave is told beside every result, right or wrong.

use super::*;

const NORMAL: &str = "Filmed at normal speed";

/// Room to drag along the tape, in points.
const LEAST_TAPE: f32 = 150.0;

/// The sample, with this typed for its rule of one metre.
fn graph_with(size: Vec2, length: &str) -> Person<'static> {
    let mut person = Person::at(size);
    open_sample(&mut person);
    // Nothing rests on them yet.
    person.find("Slow motion?");
    assert!(person.window.query_by_label("No length given").is_none());
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text(length);
    person.press(Key::Enter);
    person.click_on_video(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    person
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
            let tape = person.window.get_by_label("Frame").rect().width();
            println!("tape at {size} for {typed}: {tape}");
            assert!(tape >= LEAST_TAPE, "{tape} at {size} for {typed}");
            // They stay where they are.
            person.click("Parabola");
            person.find(told);
            person.find(NORMAL);
        }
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
    person.click_on_video(demo::pixel(0.0));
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
