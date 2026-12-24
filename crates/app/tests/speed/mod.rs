//! Saying how fast a slow-motion clip was filmed.

use super::*;

fn filmed_at(person: &Person<'_>) -> Option<f64> {
    person.session().project().filmed_at
}

fn is_open(person: &Person<'_>) -> bool {
    person.window.query_by_label("Not slow motion").is_some()
}

/// Open the list, and click in its box for a speed that is not in the list.
fn click_other(person: &mut Person<'_>, face: &str) {
    person.click(face);
    let field = person.window.get_by(|node| node.role() == Role::SpinButton);
    let at = field.rect().center();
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
    for (typed, speed) in [("240", 240.0), ("29.97", 29.97)] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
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
        person.tab_to("Slow motion?");
        person.press(Key::Enter);
        person.tab_to("Other");
        type_slowly(&mut person, typed);
        person.press(Key::Enter);
        assert_eq!(filmed_at(&person), Some(speed));
    }
}

/// "24" may be the start of "240".
#[test]
fn a_speed_that_is_half_typed_is_not_used() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "24");
    // Nothing is there to click.
    person.click_at(pos2(0.5 * LAPTOP.x, 10.0));
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));

    person.click("Slow motion?");
    person.click("120");
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(120.0), false));
    click_other(&mut person, "Filmed at 120/s");
    type_slowly(&mut person, "24");
    person.press(Key::Escape);
    assert_eq!((filmed_at(&person), is_open(&person)), (Some(120.0), false));

    person.click("Filmed at 120/s");
    person.click("Not slow motion");
    assert_eq!((filmed_at(&person), is_open(&person)), (None, false));
}
