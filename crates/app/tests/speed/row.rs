//! The speeds beside the tape while the length is being set.

use super::*;
use eframe::egui::{Rect, Shape};

const BOX: &str = "Other speed, in frames a second";

/// Room to drag along the tape, in points.
const LEAST_TAPE: f32 = 150.0;

fn begin(size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    open_sample(&mut person);
    person
}

fn video(person: &Person<'_>) -> Rect {
    let is_video = |node: &AccessKitNode<'_>| {
        node.role() == Role::Canvas && node.label().is_some_and(|name| name.starts_with("Video"))
    };
    person.window.get_by(is_video).rect()
}

fn length_text<'a>(person: &'a Person<'_>) -> &'a str {
    &person.session().length_text
}

#[test]
fn one_click_says_how_fast_it_was_filmed_and_moves_nothing() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = begin(size);
        let before = video(&person);
        let tape = person.window.get_by_label("Frame").rect().width();
        person::tell(&format!("video {before:?}, tape {tape} at {size}"));
        assert!(tape >= LEAST_TAPE, "{tape} at {size}");
        for speed in [120.0, 240.0, 480.0, 960.0] {
            person.click(&format!("Filmed at {speed}/s"));
            assert_eq!(filmed_at(&person), Some(speed), "at {size}");
            assert_eq!(video(&person), before, "{speed} at {size}");
        }
        person.click("Not slow motion");
        assert_eq!(filmed_at(&person), None);
        person.click(BOX);
        type_slowly(&mut person, "fast");
        person.press(Key::Enter);
        assert!(person.sees(WHY));
        assert_eq!(video(&person), before, "a refusal at {size}");
        person.click("Filmed at 240/s");
        assert!(!person.sees(WHY));
        // Then they make way for the button.
        person.click("Skip");
        person.find("Filmed at 240/s");
        assert!(person.window.query_by_label("Filmed at 120/s").is_none());
        assert_eq!(video(&person), before, "the next step at {size}");
    }
}

/// Their button needs more room than a small window has beside the speeds.
#[test]
fn the_ends_of_the_clip_can_be_set_meanwhile() {
    for (size, has_room) in [(LAPTOP_AT_200, false), (LAPTOP, true)] {
        let mut person = begin(size);
        let is_there = |person: &Person<'_>, name| person.window.query_by_label(name).is_some();
        let button = "Start, end and time zero";
        assert_eq!(is_there(&person, button), has_room, "at {size}");
        person.window.get_by_label("Frame").click_secondary();
        person.look();
        assert!(is_there(&person, "Start here"), "at {size}");
        person.press(Key::Escape);
        person.click("Skip");
        assert!(is_there(&person, button), "at {size}");
    }
}

/// Half the width of a screen, and the smallest window there can be, have the button and its
/// list instead.
#[test]
fn without_the_room_there_is_the_list() {
    for size in [vec2(546.0, 614.0), vec2(480.0, 320.0)] {
        let mut person = begin(size);
        let is_there = |name| person.window.query_by_label(name).is_some();
        assert!(!is_there("Filmed at 240/s"), "at {size}");
        person.click("Slow motion?");
        person.click("240");
        assert_eq!(filmed_at(&person), Some(240.0), "at {size}");
    }
}

/// It would change every speed on the graph, and nobody meant it to.
#[test]
fn a_click_that_closes_a_menu_chooses_no_speed() {
    let is_open = |person: &Person<'_>| person.window.query_by_label("mm").is_some();
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = begin(size);
        person.drag_on_video(RULE.0, RULE.1);
        for name in ["Filmed at 240/s", "Not slow motion"] {
            let before = filmed_at(&person);
            person.click("Unit of length");
            assert!(is_open(&person), "at {size}");
            person.click(name);
            assert!(!is_open(&person), "at {size}");
            assert_eq!(filmed_at(&person), before, "{name} at {size}");
            person.click(name);
            assert_ne!(filmed_at(&person), before, "{name} at {size}");
        }
        // A key that presses a button is meant for it, whatever the last click was for.
        person.click("Unit of length");
        person.click("cm");
        person.tab_to("Filmed at 480/s");
        person.press(Key::Enter);
        assert_eq!(filmed_at(&person), Some(480.0), "at {size}");
    }
}

#[test]
fn drawing_the_line_takes_the_speed_that_was_typed() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = begin(size);
        person.click(BOX);
        type_slowly(&mut person, "300");
        assert_eq!(filmed_at(&person), None, "it is not finished yet");
        person.drag_on_video(RULE.0, RULE.1);
        assert_eq!(filmed_at(&person), Some(300.0), "at {size}");
        assert!(person.session().is_drafting());
        person.type_text("1");
        person.press(Key::Enter);
        assert_eq!(person.session().step(), Step::Object);
        person.find("Filmed at 300/s");
        // It is there to change when the step is done again.
        person.click("Step: Length, done");
        person.click(BOX);
        person.type_text("29.97");
        person.press(Key::Enter);
        assert_eq!(filmed_at(&person), Some(29.97));
    }
}

#[test]
fn the_length_can_be_typed_right_after_the_speed() {
    let mut person = begin(LAPTOP);
    person.drag_on_video(RULE.0, RULE.1);
    person.click("Filmed at 240/s");
    person.type_text("0.5");
    assert_eq!(length_text(&person), "0.5");

    let mut person = begin(LAPTOP);
    person.drag_on_video(RULE.0, RULE.1);
    // The box would start again with the next key, and 0.3 become 3.
    person.type_text("0.");
    person.click("Filmed at 120/s");
    person.type_text("3");
    assert_eq!(length_text(&person), "0.");
    assert_eq!(filmed_at(&person), Some(120.0));
}

#[test]
fn what_is_no_speed_stays_refused_until_it_is_seen() {
    let two_meanings = "Use a point for the decimals, as in 29.97.";
    for size in [LAPTOP_AT_200, LAPTOP] {
        for (typed, said) in [("240fps", WHY), ("1,000", two_meanings)] {
            let mut person = begin(size);
            person.click(BOX);
            type_slowly(&mut person, typed);
            person.drag_on_video(RULE.0, RULE.1);
            assert!(person.session().is_drafting());
            assert!(person.sees(said), "{typed} at {size}");
            let is_why = |node: &AccessKitNode<'_>| {
                node.role() == Role::Label && node.value().is_some_and(|why| why.contains(said))
            };
            let why = person.window.get_by(is_why).rect();
            let all = person.window.ctx.content_rect();
            assert!(all.contains_rect(why), "{why:?} at {size}");
            person.type_text("1");
            person.press(Key::Enter);
            assert_eq!(person.session().step(), Step::Object);
            // The box is gone, so the list says it.
            assert!(is_open(&person) && person.sees(said), "{typed} at {size}");
            assert_eq!(filmed_at(&person), None);
            type_slowly(&mut person, "240");
            person.press(Key::Enter);
            assert_eq!((filmed_at(&person), is_open(&person)), (Some(240.0), false));
        }
    }
}

#[test]
fn a_comma_means_the_same_as_in_the_list() {
    let mut person = begin(LAPTOP);
    person.click(BOX);
    type_slowly(&mut person, "29,97");
    person.drag_on_video(RULE.0, RULE.1);
    assert_eq!(filmed_at(&person), Some(29.97));
}

#[test]
fn leaving_the_step_takes_what_was_typed() {
    let mut person = begin(LAPTOP);
    person.click(BOX);
    type_slowly(&mut person, "300");
    person.click("Skip");
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(300.0), false));
}

#[test]
fn escape_gives_up_what_was_typed_beside_the_tape() {
    let mut person = begin(LAPTOP);
    person.click(BOX);
    type_slowly(&mut person, "300");
    person.press(Key::Escape);
    person.click("Skip");
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
}

#[test]
fn a_double_click_on_a_speed_is_one_click() {
    let mut person = begin(LAPTOP);
    let at = person.find("Filmed at 240/s");
    double_click(&mut person, at);
    assert_eq!(filmed_at(&person), Some(240.0));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(filmed_at(&person), None, "and one step to undo");
}

#[test]
fn the_speeds_can_be_chosen_without_a_mouse() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = begin(size);
        person.tab_to("Not slow motion");
        for speed in [120.0, 240.0, 480.0, 960.0] {
            person.press(Key::Tab);
            person.press(Key::Enter);
            assert_eq!(filmed_at(&person), Some(speed), "at {size}");
        }
        person.press(Key::Tab);
        type_slowly(&mut person, "300");
        person.press(Key::Enter);
        assert_eq!(filmed_at(&person), Some(300.0), "at {size}");
        // A screen reader presses them by name.
        press_button(&mut person, "Filmed at 120/s");
        assert_eq!(filmed_at(&person), Some(120.0));
    }
}

#[test]
fn a_speed_typed_beside_the_tape_is_not_used_for_the_next_clip() {
    let folder = new_folder("speed beside the tape");
    let next = clips::hidden(&folder);
    let mut person = begin(LAPTOP);
    person.click(BOX);
    type_slowly(&mut person, "300");
    person.drop_file(&next);
    person.wait("the next clip", |p| {
        p.shows_video() && p.window.state().desk.opened() == 2
    });
    person.click("Skip");
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

#[test]
fn an_unlikely_speed_beside_the_tape_is_remarked_on() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = begin(size);
        let before = video(&person);
        person.click(BOX);
        type_slowly(&mut person, "2");
        assert!(!person.sees(SLOWER), "it is not finished yet");
        // Drawing the line takes it, and goes on as ever.
        person.drag_on_video(RULE.0, RULE.1);
        assert_eq!(filmed_at(&person), Some(2.0), "at {size}");
        assert_eq!(video(&person), before, "at {size}");
        is_in_window(&person, SLOWER);
        person.type_text("1");
        assert_eq!(length_text(&person), "1");
        assert!(person.sees(SLOWER), "at {size}");
        person.press(Key::Enter);
        assert_eq!(person.session().step(), Step::Object);
        // It is still beside the speed, which is a button now.
        is_in_window(&person, SLOWER);

        let mut person = begin(size);
        person.click(BOX);
        type_slowly(&mut person, "2");
        person.press(Key::Enter);
        assert!(person.sees(SLOWER), "at {size}");
        person.click("Filmed at 240/s");
        assert!(!person.sees(SLOWER), "at {size}");
    }
}

/// It said "O...", which nobody can read.
#[test]
fn the_box_for_another_speed_says_what_it_is_for() {
    let person = begin(LAPTOP);
    let shapes = person.window.output().shapes.iter();
    let hints: Vec<bool> = shapes
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == "Other" => Some(text.galley.elided),
            _ => None,
        })
        .collect();
    assert_eq!(hints, [false]);
}
