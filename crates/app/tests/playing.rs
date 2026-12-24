//! A person playing the clip slowly or in a loop, and going to a frame by typing it
//! or with the wheel.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, Role, TouchPhase, Vec2, vec2,
};
use egui_kittest::kittest::Queryable;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_core::demo;

const MENU: &str = "Speed, loop, start and end";
const BOX: &str = "Time or frame to go to";

fn choose(person: &mut Person<'_>, name: &str) {
    person.click(MENU);
    person.click(name);
}

/// Play from the start of the part, and list the frames as they come.
fn play(person: &mut Person<'_>, until: impl Fn(&[usize], &Person<'_>) -> bool) -> Vec<usize> {
    person.press(Key::Home);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    person.click("Play");
    let mut shown = vec![person.session().frame()];
    for _ in 0..20_000 {
        if until(&shown, person) {
            return shown;
        }
        person.window.step();
        let frame = person.session().frame();
        if shown.last() != Some(&frame) {
            shown.push(frame);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("it played on and on: {shown:?}");
}

fn largest_step(shown: &[usize]) -> usize {
    let steps = shown.windows(2).map(|two| two[1] - two[0]);
    steps.max().unwrap()
}

#[test]
fn a_clip_plays_at_the_speed_chosen_and_keeps_its_times() {
    for size in [LAPTOP, LAPTOP_AT_200] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let project = person.session().project().clone();
        let ended = |_: &[usize], p: &Person<'_>| !p.session().is_playing();
        let full = largest_step(&play(&mut person, ended));
        choose(&mut person, "Quarter speed");
        let quarter = largest_step(&play(&mut person, ended));
        assert!(full >= 2 * quarter, "{full} and {quarter} at {size}");
        assert_eq!(person.session().project(), &project);
        // The menu says which is chosen, and it can be put back.
        choose(&mut person, "Full speed");
        assert_eq!(largest_step(&play(&mut person, ended)), full);
    }
}

#[test]
fn a_loop_stays_in_the_part_used_until_it_is_paused() {
    let mut person = Person::at(LAPTOP_AT_200);
    open_sample(&mut person);
    for _ in 0..2 {
        person.press_with(Modifiers::SHIFT, Key::ArrowRight);
    }
    choose(&mut person, "Start here");
    person.press_with(Modifiers::SHIFT, Key::ArrowRight);
    choose(&mut person, "End here");
    choose(&mut person, "Loop");
    let turns = |shown: &[usize]| shown.windows(2).filter(|two| two[1] < two[0]).count();
    let shown = play(&mut person, |shown, _| turns(shown) == 3);
    assert!(shown.iter().all(|f| (20..=30).contains(f)), "{shown:?}");
    assert_eq!(shown.iter().filter(|frame| **frame == 30).count(), 3);
    assert!(person.session().is_playing());
    person.press(Key::Space);
    assert!(!person.session().is_playing());
}

fn wheel(person: &mut Person<'_>, held: Modifiers, unit: MouseWheelUnit, delta: Vec2) {
    let tape = person.window.get_by_label("Frame").rect().center();
    person.window.event(Event::PointerMoved(tape));
    person.window.step();
    person.window.event_modifiers(
        Event::MouseWheel {
            unit,
            delta,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: held,
        },
        held,
    );
    person.look();
}

#[test]
fn the_wheel_over_the_tape_moves_through_the_clip() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let (line, point) = (MouseWheelUnit::Line, MouseWheelUnit::Point);
    let (none, shift) = (Modifiers::NONE, Modifiers::SHIFT);
    for (held, unit, delta, frame) in [
        (none, line, vec2(0.0, -1.0), 1),
        (none, line, vec2(0.0, -2.0), 3),
        (shift, line, vec2(0.0, -1.0), 13),
        // As macOS turns it.
        (shift, line, vec2(-1.0, 0.0), 23),
        (none, line, vec2(0.0, 1.0), 22),
        // Small movements of the fingers add up.
        (none, point, vec2(0.0, -8.0), 22),
        (none, point, vec2(0.0, -8.0), 23),
        (shift, line, vec2(0.0, 9.0), 0),
    ] {
        wheel(&mut person, held, unit, delta);
        assert_eq!(person.session().frame(), frame, "after {delta} of {unit:?}");
    }
}

fn is_typing(person: &Person<'_>) -> bool {
    person.window.query_by_label(BOX).is_some()
}

fn type_place(person: &mut Person<'_>, text: &str) {
    person.type_text(text);
    person.press(Key::Enter);
}

fn clock(person: &Person<'_>) -> Pos2 {
    let time = person.session().clock(person.session().frame());
    let clock = person
        .window
        .get_by(|node| node.role() == Role::Label && node.value().is_some_and(|text| text == time));
    clock.rect().center()
}

#[test]
fn a_click_on_the_time_lets_a_frame_or_a_time_be_typed() {
    for size in [LAPTOP, LAPTOP_AT_200] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        // It keeps still, whatever is beside it.
        let tape = |p: &Person<'_>| p.window.get_by_label("Frame").rect();
        let place = tape(&person);
        // The number is left out where the tape needs the room.
        assert_eq!(person.sees("frame 0"), size == LAPTOP, "at {size}");
        person.click_at(clock(&person));
        assert_eq!(tape(&person), place, "at {size}");
        type_place(&mut person, "45");
        assert_eq!(tape(&person), place, "at {size}");
        assert_eq!(person.session().frame(), 45, "at {size}");
        assert!(!is_typing(&person));
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        assert!(person.sees(&person.session().clock(45)));

        // The time of the graph, wherever it counts from.
        choose(&mut person, "Time zero here");
        person.click_at(clock(&person));
        type_place(&mut person, "-0.25 s");
        let frame = person.session().frame();
        let dots = person.session().graph().dots;
        let dot = dots.iter().find(|dot| dot.frame == frame).unwrap();
        assert!((dot.time + 0.25).abs() < 0.02, "{} at {size}", dot.time);
    }
}

#[test]
fn a_wrong_place_is_explained_and_can_be_corrected_or_left() {
    let mut person = Person::at(LAPTOP_AT_200);
    open_sample(&mut person);
    person.click("Skip");
    // With the keyboard alone. Marking by hand has a use for Enter as well.
    person.click("Mark by hand");
    person.tab_to("Go to another time or frame");
    person.press(Key::Enter);
    assert!(is_typing(&person));
    type_place(&mut person, "99");
    let last = format!("The last frame is {}.", demo::FRAMES - 1);
    assert!(person.sees(&last));
    assert_eq!(person.session().frame(), 0);
    // It is still there, to be put right.
    person.press(Key::Backspace);
    assert!(!person.sees(&last));
    person.press(Key::Enter);
    assert_eq!((person.session().frame(), is_typing(&person)), (9, false));

    let aim = person.session().aim();
    person.tab_to("Go to another time or frame");
    person.press(Key::Enter);
    person.type_text("30");
    person.press(Key::Escape);
    assert!(!is_typing(&person));
    assert_eq!((person.session().frame(), person.session().aim()), (9, aim));
}
