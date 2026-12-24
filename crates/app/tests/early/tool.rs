//! The tools of the list get clicks and drags only for a picture that can be seen, as
//! the rest of the window does. The tape measure stands for all of them.

use super::*;
use crate::gap::MISSING;
use tracker_app::model::Aim;

const FAR: Point = Point { x: 50.0, y: 10.0 };

/// The tape measure is in hand, over a picture that can be seen.
fn with_tape(is_slow: bool) -> Person<'static> {
    let mut person = opened(is_slow);
    person.click("Tools");
    person.type_text("ruler");
    person.press(Key::Enter);
    assert_eq!(person.session().aim(), Aim::InHand);
    draw(&mut person);
    draw(&mut person);
    person
}

/// The same with a tape from one place to the other.
fn with_one_tape(is_slow: bool) -> Person<'static> {
    let mut person = with_tape(is_slow);
    person.drag_on_video(HERE, THERE);
    assert_eq!(tapes(&person), 1);
    draw(&mut person);
    person
}

/// How many tapes there are.
fn tapes(person: &Person<'_>) -> usize {
    let is_there = |n: &usize| {
        let name = format!("Delete Tape {n}");
        person.window.query_by_label(&name).is_some()
    };
    (1..9).take_while(is_there).count()
}

/// Another frame is asked for, and its picture is not on the screen yet.
fn ask_for_the_next(person: &mut Person<'_>) {
    person.press(Key::PageDown);
    assert_eq!(person.session().frame(), 1);
}

#[test]
fn a_tape_is_not_put_on_a_picture_nobody_could_see() {
    let mut person = with_tape(true);
    ask_for_the_next(&mut person);
    person.drag_on_video(HERE, THERE);
    assert_eq!((tapes(&person), lost(&person)), (0, 1));
    draw(&mut person);
    person.drag_on_video(HERE, THERE);
    assert_eq!(tapes(&person), 1);
}

/// A lost click must not leave half a tape behind.
#[test]
fn a_click_with_a_tape_is_used_or_said_to_be_lost() {
    for by_key in [false, true] {
        let mut person = with_tape(true);
        ask_for_the_next(&mut person);
        if by_key {
            person.tab_to("Video. ");
        }
        let one = if by_key {
            vec![key(Key::Enter)]
        } else {
            clicking(person.on_screen(FAR))
        };
        at_once(&mut person, one);
        person.look();
        assert_eq!(lost(&person), 1, "keys {by_key}");
        draw(&mut person);
        click(&mut person, HERE);
        assert_eq!(tapes(&person), 0, "keys {by_key}");
        click(&mut person, THERE);
        assert_eq!(tapes(&person), 1, "keys {by_key}");
    }
}

#[test]
fn clicks_with_a_tape_heard_of_all_at_once_are_told_apart() {
    for is_slow in [false, true] {
        let mut person = with_tape(is_slow);
        let (here, there) = (person.on_screen(HERE), person.on_screen(THERE));
        at_once(&mut person, [clicking(here), clicking(there)].concat());
        person.look();
        assert_eq!((tapes(&person), lost(&person)), (1, 0), "slow {is_slow}");
    }
}

#[test]
fn a_click_right_before_the_tape_is_left_is_said_to_be_lost() {
    for is_slow in [false, true] {
        let mut person = with_tape(is_slow);
        let (here, done) = (person.on_screen(HERE), person.find("Done"));
        at_once(&mut person, [clicking(here), clicking(done)].concat());
        person.look();
        assert_eq!(person.session().aim(), Aim::Length);
        assert!(person.session().line().is_none());
        assert_eq!(lost(&person), 1, "slow {is_slow}");
    }
}

#[test]
fn a_tape_is_for_one_picture_in_one_place_or_there_is_none() {
    for (is_slow, change) in MEANWHILE {
        let mut person = with_tape(is_slow);
        let (from, to) = (person.on_screen(HERE), person.on_screen(THERE));
        take_hold(&mut person, from, to);
        change(&mut person);
        let_go(&mut person, to);
        assert_eq!(tapes(&person), 0);
        // Nothing of it is left for the next click to end.
        click(&mut person, FAR);
        assert_eq!(tapes(&person), 0);
        click(&mut person, HERE);
        assert_eq!(tapes(&person), 1);
    }
}

#[test]
fn the_end_of_a_tape_goes_back_if_the_picture_changes_under_it() {
    for (is_slow, change) in MEANWHILE {
        let mut person = with_one_tape(is_slow);
        let before = person.session().project().clone();
        let (from, to) = (person.on_screen(THERE), person.on_screen(FAR));
        take_hold(&mut person, from, to);
        assert_ne!(person.session().project(), &before);
        change(&mut person);
        let_go(&mut person, to);
        assert_eq!(person.session().project(), &before);
    }
}

#[test]
fn the_end_of_a_tape_waits_for_the_picture() {
    let mut person = with_one_tape(true);
    let before = person.session().project().clone();
    ask_for_the_next(&mut person);
    person.drag_on_video(THERE, FAR);
    assert_eq!(person.session().project(), &before);
    assert_eq!(lost(&person), 1);

    draw(&mut person);
    person.press(Key::PageUp);
    person.tab_to("Tape 1, second end");
    person.press(Key::ArrowDown);
    assert_eq!(person.session().project(), &before);
    assert!(lost(&person) > 0);
    draw(&mut person);
    person.press(Key::ArrowDown);
    assert_ne!(person.session().project(), &before);
}

/// Moving an end is not drawing another tape.
#[test]
fn moving_the_end_of_a_tape_makes_no_other() {
    for is_slow in [false, true] {
        let mut person = with_one_tape(is_slow);
        let before = person.session().project().clone();
        person.drag_on_video(THERE, FAR);
        assert_ne!(person.session().project(), &before);
        assert_eq!((tapes(&person), lost(&person)), (1, 0), "slow {is_slow}");
        // Nor is a click on one half a tape.
        draw(&mut person);
        click(&mut person, FAR);
        click(&mut person, HERE);
        assert_eq!((tapes(&person), lost(&person)), (1, 0), "slow {is_slow}");
    }
}

/// The tape itself can be seen there, so it can be moved.
#[test]
fn the_end_of_a_tape_moves_in_a_frame_without_a_picture() {
    for is_slow in [false, true] {
        let mut person = with_one_tape(is_slow);
        for _ in 0..MISSING {
            person.press(Key::PageDown);
            draw(&mut person);
        }
        assert_eq!(person.session().frame(), MISSING);
        let before = person.session().project().clone();
        person.drag_on_video(THERE, FAR);
        assert_ne!(person.session().project(), &before);
        assert_eq!((tapes(&person), lost(&person)), (1, 0), "slow {is_slow}");
        // But there is nothing to measure.
        draw(&mut person);
        person.drag_on_video(Point::new(25.0, 40.0), Point::new(55.0, 40.0));
        assert_eq!((tapes(&person), lost(&person)), (1, 1), "slow {is_slow}");
    }
}
