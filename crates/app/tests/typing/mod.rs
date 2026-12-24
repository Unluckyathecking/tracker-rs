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
