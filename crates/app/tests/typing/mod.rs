//! What the boxes for numbers and lengths take, typed or pasted.

use super::*;
use eframe::egui::Event;
use tracker_app::model::Unit;

/// Click the one box for a number that is not a length.
fn click_box(person: &mut Person<'_>) {
    let field = person.window.get_by(|node| node.role() == Role::SpinButton);
    let at = field.rect().center();
    person.click_at(at);
}

fn paste(person: &mut Person<'_>, text: &str) {
    person.window.event(Event::Paste(text.into()));
    person.look();
}

/// In place of all that is in the box.
fn paste_over(person: &mut Person<'_>, text: &str) {
    person.press_with(Modifiers::COMMAND, Key::A);
    paste(person, text);
}

#[test]
fn two_numbers_are_not_joined_into_a_number_of_frames() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click("Mark by hand");
    // The box is there from the first point on.
    person.click_on_video(demo::pixel(0.0));
    let before = person.session().every();
    assert_ne!(before, 12);
    for (text, is_pasted, taken) in [
        ("1 2", false, before),
        ("1\n2", true, before),
        ("12", false, 12),
        ("1 0", false, 12),
        (" 3\n", true, 3),
        ("1,5", true, 3),
        ("1.5", true, 3),
        ("0.30 m", true, 3),
    ] {
        click_box(&mut person);
        if is_pasted {
            paste(&mut person, text);
        } else {
            for key in text.chars() {
                person.type_text(&key.to_string());
            }
        }
        person.press(Key::Enter);
        assert_eq!(person.session().every(), taken, "{text:?}");
    }
}

#[test]
fn a_number_of_frames_counts_for_the_click_that_leaves_its_box() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    person.click_on_video(demo::pixel(0.0));
    person.wait("the next picture", |p| p.window.state().is_up_to_date());
    let frame = person.session().frame();
    click_box(&mut person);
    person.type_text("7");
    person.click_on_video(demo::pixel(person.session().clip.time(frame)));
    assert_eq!(person.session().frame(), frame + 7);
}

#[test]
fn a_huge_paste_does_not_reach_a_box() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    paste(&mut person, "0.75");
    assert_eq!(person.session().length_text, "0.75");
    paste_over(&mut person, &"1".repeat(1_000_000));
    assert_eq!(person.session().length_text, "0.75");
}

/// Part of a number may be another number.
#[test]
fn a_long_length_is_pasted_whole_or_refused() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    let texts = [
        // First, as a unit that was typed stays for the next number.
        format!("{}12.5", " ".repeat(38)),
        format!("30.{} cm", "0".repeat(40)),
        format!("0.30{}0.40", "\n".repeat(36)),
    ];
    let read = texts.map(|text| {
        paste_over(&mut person, &text);
        person.session().typed_length().ok()
    });
    let (cm, m) = (Unit::Centimetres, Unit::Metres);
    assert_eq!(read, [Some((12.5, m)), Some((30.0, cm)), None]);
}

#[test]
fn a_long_filming_speed_is_pasted_whole_or_refused() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let texts = [
        format!("24{}50", "\n".repeat(40)),
        format!("{}240", " ".repeat(38)),
        format!("30.{} km", "0".repeat(40)),
    ];
    let taken = texts.map(|text| {
        person.click("Other speed, in frames a second");
        paste_over(&mut person, &text);
        person.press(Key::Enter);
        person.session().project().filmed_at
    });
    // What is refused leaves the speed as it was.
    assert_eq!(taken, [None, Some(240.0), Some(240.0)]);
}

/// As Linux does with whatever is selected in any program.
#[test]
fn a_huge_text_from_the_middle_button_does_not_either() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    let pos = person.find("Length");
    person.window.event(Event::PointerMoved(pos));
    person.look();
    for text in ["0.75".to_owned(), "1".repeat(1_000_000)] {
        person.window.event(Event::MiddleClickPaste { pos, text });
        person.look();
        assert_eq!(person.session().length_text, "0.75");
    }
}

/// Enter means that elsewhere, but here it only ends the typing.
#[test]
fn enter_in_the_box_for_frames_skips_no_frame() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    person.click_on_video(demo::pixel(0.0));
    let frame = person.session().frame();
    click_box(&mut person);
    person.type_text("7");
    person.press(Key::Enter);
    let session = person.session();
    assert_eq!((session.every(), session.frame()), (7, frame));
    person.press(Key::Enter);
    assert_eq!(person.session().frame(), frame + 7);
}

/// The graph of the velocity, with room for all that is under it.
fn graph_the_velocity() -> Person<'static> {
    let mut person = Person::at(Vec2::new(1920.0, 1080.0));
    graph_the_sample(&mut person);
    let session = person.window.state_mut().desk.session_mut();
    session.unwrap().draw(Kind::Velocity, Way::Up);
    person.look();
    person
}

fn smoothed(person: &Person<'_>) -> usize {
    person.session().project().window
}

#[test]
fn points_smoothed_together_are_one_whole_number() {
    let mut person = graph_the_velocity();
    let before = smoothed(&person);
    assert_ne!(before, 15);
    let texts = ["1 5", "1\n5", "1,5", "9.5", "9 m", " 15\n", "1 1"];
    let taken = texts.map(|text| {
        click_box(&mut person);
        paste_over(&mut person, text);
        person.press(Key::Enter);
        smoothed(&person)
    });
    assert_eq!(taken, [before, before, before, before, before, 15, 15]);
}

#[test]
fn points_smoothed_together_count_once_the_box_is_left() {
    let mut person = graph_the_velocity();
    let before = smoothed(&person);
    click_box(&mut person);
    for key in ["1", "5"] {
        person.type_text(key);
        assert_eq!(smoothed(&person), before);
    }
    // Its numbers come above the box.
    person.click("Parabola");
    assert_eq!(smoothed(&person), 15);
}
