//! Buttons are dealt with before the video, and most keys after it, whatever came
//! first. A click must not change its meaning because of that.

use super::*;
use tracker_app::model::Aim;

/// A click on the video, with the mouse or the keyboard.
fn one(person: &Person<'_>, by_key: bool) -> Vec<Event> {
    if by_key {
        vec![key(Key::Enter)]
    } else {
        clicking(person.on_screen(THERE))
    }
}

fn undo() -> Event {
    Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }
}

/// Frames 0 and 1 are marked, and the next click is for a frame after them.
fn two_marks(is_slow: bool, by_key: bool) -> Person<'static> {
    let mut person = marking_with(is_slow);
    for at in [HERE, THERE] {
        click(&mut person, at);
        draw(&mut person);
    }
    // The frame after them has no picture.
    person.press(Key::PageDown);
    if by_key {
        person.tab_to("Video. ");
    }
    draw(&mut person);
    assert_eq!(marked(&person), [0, 1]);
    person
}

/// Each way to click, on fast graphics and slow.
const WAYS: [(bool, bool); 4] = [(false, false), (false, true), (true, false), (true, true)];

#[test]
fn a_click_right_before_a_button_is_said_to_be_lost() {
    for (is_slow, by_key) in WAYS {
        for (button, left) in [("Done", vec![0, 1]), ("Undo", vec![0])] {
            let case = format!("slow {is_slow}, keys {by_key}, {button}");
            let mut person = two_marks(is_slow, by_key);
            let press = clicking(person.find(button));
            let events = [one(&person, by_key), press].concat();
            at_once(&mut person, events);
            person.look();
            assert_eq!(marked(&person), left, "{case}");
            assert_eq!(lost(&person), 1, "{case}");
            assert_eq!(
                person.session().aim() == Aim::Nothing,
                button == "Done",
                "{case}"
            );
        }
    }
}

#[test]
fn a_click_and_undo_count_in_the_order_they_came() {
    for (is_slow, by_key) in WAYS {
        let case = format!("slow {is_slow}, keys {by_key}");
        let mut person = two_marks(is_slow, by_key);
        let events = [vec![undo()], one(&person, by_key)].concat();
        at_once(&mut person, events);
        person.look();
        assert_eq!(marked(&person), [0], "{case}");
        assert_eq!(lost(&person), 1, "{case}");

        let mut person = two_marks(is_slow, by_key);
        let events = [one(&person, by_key), vec![undo()]].concat();
        at_once(&mut person, events);
        person.look();
        assert_eq!(marked(&person), [0, 1], "{case}");
        assert_eq!(lost(&person), 0, "{case}");
    }
}

#[test]
fn a_click_after_a_key_that_changes_what_it_is_for_is_said_to_be_lost() {
    for is_slow in [false, true] {
        for before in [Key::Escape, Key::Backspace, Key::Enter] {
            let mut person = two_marks(is_slow, false);
            let events = [vec![key(before)], one(&person, false)].concat();
            at_once(&mut person, events);
            person.look();
            assert_eq!(marked(&person), [0, 1], "slow {is_slow}, {before:?}");
            assert_eq!(lost(&person), 1, "slow {is_slow}, {before:?}");
        }
    }
}

/// Marking the last frame puts the tool down.
#[test]
fn a_second_click_on_the_last_frame_is_said_to_be_lost() {
    for (is_slow, by_key) in WAYS {
        let mut person = marking_with(is_slow);
        person.press(Key::End);
        if by_key {
            person.tab_to("Video. ");
        }
        draw(&mut person);
        let click = one(&person, by_key);
        at_once(&mut person, [click.clone(), click].concat());
        person.look();
        assert_eq!(marked(&person).len(), 1, "slow {is_slow}, keys {by_key}");
        assert_eq!(lost(&person), 1, "slow {is_slow}, keys {by_key}");
    }
}

#[test]
fn a_click_for_the_length_is_not_one_on_the_object() {
    let mut person = opened(true);
    draw(&mut person);
    let skip = person.find("Skip");
    let events = [one(&person, false), clicking(skip)].concat();
    at_once(&mut person, events);
    person.look();
    assert_ne!(person.session().aim(), Aim::Length);
    assert!(marked(&person).is_empty());
    assert_eq!(lost(&person), 1);
}

/// A click on the video means nothing beside the graph, so there is nothing to say.
#[test]
fn a_click_that_is_for_nothing_is_not_said_to_be_lost() {
    let mut person = two_marks(true, false);
    person.click("Done");
    draw(&mut person);
    let mark = person.find("Add point");
    for events in [one(&person, false), clicking(mark)] {
        at_once(&mut person, events);
        person.look();
        assert_eq!(lost(&person), 0);
    }
    assert_eq!(marked(&person), [0, 1]);
}
