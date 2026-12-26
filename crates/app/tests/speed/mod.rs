//! Saying how fast a slow-motion clip was filmed. The list is there once the step for the
//! length is over.

mod row;

use super::*;
use eframe::egui::{Event, PointerButton, Pos2, vec2};
use egui_kittest::kittest::AccessKitNode;

const WHY: &str = "This is not a speed, so nothing was set.";

const SLOWER: &str = "The filming speed is slower than the clip plays.";
const FASTER: &str = "The filming speed is faster than most cameras can film.";

fn filmed_at(person: &Person<'_>) -> Option<f64> {
    person.session().project().filmed_at
}

fn is_open(person: &Person<'_>) -> bool {
    person.window.query_by_label("Not slow motion").is_some()
}

/// Open the list, and click in its box for a speed that is not in the list.
fn click_other(person: &mut Person<'_>, face: &str) {
    person.click(face);
    let is_box = |node: &AccessKitNode<'_>| {
        node.role() == Role::TextInput && node.label().is_some_and(|name| name == "Other")
    };
    let at = person.window.get_by(is_box).rect().center();
    person.click_at(at);
    assert!(is_open(person), "the list closed before anything was typed");
}

fn type_slowly(person: &mut Person<'_>, text: &str) {
    for key in text.chars() {
        person.type_text(&key.to_string());
    }
}

#[test]
fn a_speed_that_is_not_in_the_list_can_be_typed() {
    for (typed, speed) in [("240", 240.0), ("29.97", 29.97), ("29,97", 29.97)] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        person.click("Skip");
        click_other(&mut person, "Slow motion?");
        type_slowly(&mut person, typed);
        assert_eq!(filmed_at(&person), None, "{typed} is not finished yet");
        person.press(Key::Enter);
        assert_eq!(filmed_at(&person), Some(speed));
        assert!(!is_open(&person));
    }
}

#[test]
fn a_speed_can_be_typed_without_a_mouse() {
    for (typed, speed) in [("240", 240.0), ("29.97", 29.97)] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        person.click("Skip");
        person.tab_to("Slow motion?");
        person.press(Key::Enter);
        person.tab_to("Other");
        type_slowly(&mut person, typed);
        person.press(Key::Enter);
        assert_eq!(filmed_at(&person), Some(speed));
    }
}

#[test]
fn leaving_the_box_takes_the_speed_and_nothing_else() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click("Mark by hand");
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "240");
    person.click_on_video(demo::pixel(0.0));
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(240.0), false));
    // The click only closed the list. The next one marks.
    assert!(person.session().object().marks.is_empty());
    person.click_on_video(demo::pixel(0.0));
    assert_eq!(person.session().object().marks.len(), 1);

    click_other(&mut person, "Filmed at 240/s");
    type_slowly(&mut person, "29.97");
    person.press(Key::Tab);
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(29.97), false));
    person.find("Filmed at 29.97/s");
}

#[test]
fn escape_gives_up_what_was_typed() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "240");
    person.press(Key::Escape);
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
    // Nor does it come back.
    click_other(&mut person, "Slow motion?");
    click_away(&mut person);
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
}

#[test]
fn what_is_no_speed_is_refused_in_words() {
    for typed in ["fast", "24 30", "0"] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        person.click("Skip");
        person.click("Slow motion?");
        person.click("120");
        assert!(!is_open(&person));
        for leave in [click_away, enter, tab] {
            click_other(&mut person, "Filmed at 120/s");
            type_slowly(&mut person, typed);
            assert!(!person.sees(WHY), "{typed} is not finished yet");
            leave(&mut person);
            assert!(is_open(&person) && person.sees(WHY), "{typed}");
            assert_eq!(filmed_at(&person), Some(120.0));
            // It has been told, so now it may close.
            click_away(&mut person);
            assert_eq!((filmed_at(&person), is_open(&person)), (Some(120.0), false));
        }
        // What is typed next replaces it.
        click_other(&mut person, "Filmed at 120/s");
        assert!(!person.sees(WHY));
        type_slowly(&mut person, typed);
        click_away(&mut person);
        type_slowly(&mut person, "240");
        assert!(!person.sees(WHY));
        person.press(Key::Enter);
        assert_eq!((filmed_at(&person), is_open(&person)), (Some(240.0), false));
        person.click("Filmed at 240/s");
        person.click("Not slow motion");
        assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
    }
}

#[test]
fn keys_for_the_box_do_nothing_to_the_marks() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    person.click_on_video(demo::pixel(0.0));
    let frame = person.session().frame();
    let still = |person: &Person<'_>| {
        let session = person.session();
        let marking = session.aim() == Aim::Object(Tool::Mark);
        marking && session.frame() == frame && session.object().marks.len() == 1
    };
    click_other(&mut person, "Filmed at normal speed");
    type_slowly(&mut person, "fast");
    person.press(Key::Enter);
    assert!(person.sees(WHY) && still(&person));
    person.press(Key::Escape);
    assert!(!is_open(&person) && still(&person));

    click_other(&mut person, "Filmed at normal speed");
    type_slowly(&mut person, "240");
    hold(&mut person, Key::Enter);
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(240.0), false));
    assert!(still(&person), "{}", person.session().frame());
    // Once it is let go, it means the marks again.
    person.press(Key::Enter);
    assert!(person.session().frame() > frame);
    person.press(Key::Escape);
    assert_ne!(person.session().aim(), Aim::Object(Tool::Mark));
}

/// As a finger does that rests on it for a while.
fn hold(person: &mut Person<'_>, key: Key) {
    let event = |pressed, repeat| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat,
        modifiers: Modifiers::NONE,
    };
    for (pressed, repeat) in [(true, false), (true, true), (true, true), (false, false)] {
        person.window.event(event(pressed, repeat));
        person.look();
    }
}

#[test]
fn a_double_click_outside_is_one_click() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    let ball = person.on_screen(demo::pixel(0.0));
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "240fps");
    double_click(&mut person, ball);
    assert!(is_open(&person) && person.sees(WHY));
    // The next key goes to the box.
    type_slowly(&mut person, "240");
    double_click(&mut person, ball);
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(240.0), false));
    assert!(person.session().object().marks.is_empty());
    // So is one on a speed in the list.
    person.click("Filmed at 240/s");
    let normal = person.find("Not slow motion");
    double_click(&mut person, normal);
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
    assert!(person.session().object().marks.is_empty());
    person.click_at(ball);
    assert_eq!(person.session().object().marks.len(), 1);
}

/// Faster than the frames of the harness, which are a quarter of a second apart.
fn double_click(person: &mut Person<'_>, at: Pos2) {
    person.window.event(Event::PointerMoved(at));
    person.window.step();
    for pressed in [true, false, true, false] {
        person.window.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        let now = person.window.ctx.input(|i| i.time);
        person.window.input_mut().time = Some(now + 0.05);
        person.window.step();
    }
    // The harness goes on counting from here.
    person.window.input_mut().time = None;
    person.look();
}

#[test]
fn why_it_is_refused_fits_in_a_small_window() {
    for size in [LAPTOP_AT_200, vec2(480.0, 320.0)] {
        for typed in ["fast", "1,000"] {
            let mut person = Person::at(size);
            open_sample(&mut person);
            person.click("Skip");
            click_other(&mut person, "Slow motion?");
            type_slowly(&mut person, typed);
            person.press(Key::Enter);
            let is_why = |node: &AccessKitNode<'_>| {
                let text = node.value().unwrap_or_default();
                node.role() == Role::Label && text.contains("so nothing was set.")
            };
            let why = person.window.get_by(is_why).rect();
            let all = person.window.ctx.content_rect();
            assert!(all.contains_rect(why), "{why:?} at {size}");
            person.find("Not slow motion");
            person.find("960");
        }
    }
}

/// As a screen reader does, which needs neither the mouse nor the keyboard.
#[test]
fn pressing_the_button_again_takes_the_speed() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "fast");
    press_button(&mut person, "Slow motion?");
    assert!(is_open(&person) && person.sees(WHY));
    type_slowly(&mut person, "240");
    press_button(&mut person, "Slow motion?");
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(240.0), false));
}

fn press_button(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).click_accesskit();
    person.look();
}

#[test]
fn what_was_typed_for_one_clip_is_not_used_for_the_next() {
    let folder = new_folder("speed of another clip");
    let next = clips::hidden(&folder);
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "240");
    person.drop_file(&next);
    person.wait("the next clip", |p| {
        p.shows_video() && p.window.state().desk.opened() == 2
    });
    assert_eq!(filmed_at(&person), None);
    person.click("Skip");
    assert!(!is_open(&person));
    click_other(&mut person, "Slow motion?");
    click_away(&mut person);
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

#[test]
fn a_comma_that_can_mean_two_things_is_asked_about() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "1,000");
    person.press(Key::Enter);
    assert!(is_open(&person) && person.sees("Use a point for the decimals, as in 29.97."));
    assert_eq!(filmed_at(&person), None);
}

#[test]
fn tab_leaves_the_list_and_shift_tab_stays_in_it() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    for (held, stays) in [(Modifiers::SHIFT, true), (Modifiers::NONE, false)] {
        person.tab_to("Slow motion?");
        person.press(Key::Enter);
        person.tab_to("Other");
        person.press_with(held, Key::Tab);
        assert_eq!(is_open(&person), stays, "{held:?}");
        assert_eq!(filmed_at(&person), None);
        person.press(Key::Escape);
    }
}

/// As a slow computer hears of them.
#[test]
fn both_clicks_in_one_frame_take_the_speed() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "240");
    let pos = pos2(0.5 * LAPTOP.x, 0.5 * LAPTOP.y);
    person.window.event(Event::PointerMoved(pos));
    person.window.step();
    let clicks = [true, false, true, false].map(|pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    // Events that are queued would each get a frame of their own.
    person.window.input_mut().events.extend(clicks);
    person.window.step();
    person.look();
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(240.0), false));
}

/// The sample plays at 60 pictures a second. One digit in place of three makes every result
/// wrong by the same factor, but a time-lapse is slower too, so the speed is taken.
#[test]
fn an_unlikely_speed_is_taken_and_remarked_on() {
    for size in [LAPTOP, LAPTOP_AT_200, vec2(480.0, 320.0)] {
        for (typed, speed, remark) in [
            ("2", 2.0, Some(SLOWER)),
            ("24000", 24_000.0, Some(FASTER)),
            ("60", 60.0, None),
            ("240", 240.0, None),
        ] {
            let mut person = Person::at(size);
            open_sample(&mut person);
            person.click("Skip");
            click_other(&mut person, "Slow motion?");
            type_slowly(&mut person, typed);
            assert!(!person.sees(SLOWER), "{typed} is not finished yet");
            person.press(Key::Enter);
            assert_eq!((filmed_at(&person), is_open(&person)), (Some(speed), false));
            for text in [SLOWER, FASTER] {
                assert_eq!(person.sees(text), remark == Some(text), "{typed} at {size}");
            }
            let Some(text) = remark else { continue };
            is_in_window(&person, text);
            // It takes no click from the video, and goes with the first one anywhere.
            person.click("Mark by hand");
            assert!(!person.sees(text), "{typed} at {size}");
            // Whoever looks again finds it below the box.
            person.click(&format!("Filmed at {speed}/s"));
            is_in_window(&person, text);
        }
    }
}

fn is_in_window(person: &Person<'_>, text: &str) {
    let is_it = |node: &AccessKitNode<'_>| {
        node.role() == Role::Label && node.value().is_some_and(|said| said.contains(text))
    };
    let all = person.window.ctx.content_rect();
    let place = person.window.get_by(is_it).rect();
    assert!(all.contains_rect(place), "{place:?} in {all:?}");
}

fn click_away(person: &mut Person<'_>) {
    person.click_at(pos2(0.5 * LAPTOP.x, 0.5 * LAPTOP.y));
}

fn enter(person: &mut Person<'_>) {
    person.press(Key::Enter);
}

fn tab(person: &mut Person<'_>) {
    person.press(Key::Tab);
}
