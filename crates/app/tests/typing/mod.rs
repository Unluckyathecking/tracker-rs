//! What the boxes for numbers and lengths take, typed or pasted.

use super::*;
use eframe::egui::Event;

fn paste(person: &mut Person<'_>, text: &str) {
    person.window.event(Event::Paste(text.into()));
    person.look();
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
        let field = person.window.get_by(|node| node.role() == Role::SpinButton);
        let at = field.rect().center();
        person.click_at(at);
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
    let field = person.window.get_by(|node| node.role() == Role::SpinButton);
    let at = field.rect().center();
    person.click_at(at);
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
    paste(&mut person, &"1".repeat(1_000_000));
    assert_eq!(person.session().length_text, "0.75");
    paste(&mut person, &"1".repeat(100));
    assert_eq!(person.session().length_text.len(), 40);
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
