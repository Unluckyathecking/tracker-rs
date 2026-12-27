//! What takes work away must be meant. A second click that comes at once was meant for what
//! was there before.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};

fn take(person: &mut Person<'_>, tool: &str) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text(tool);
    person.press(Key::Enter);
    assert!(person.session().in_hand().is_some());
}

/// "Delete point" comes where "Done" was.
#[test]
fn a_double_click_on_done_deletes_no_point() {
    let sizes = [SMALLEST, LAPTOP_AT_200, LAPTOP, vec2(600.0, 400.0)];
    for size in sizes {
        for tool in ["model", "practical", "tape"] {
            let mut person = Person::at(size);
            graph_the_sample(&mut person);
            take(&mut person, tool);
            let before = person.session().project().clone();
            let done = person.find("Done");
            person.double_click(done);
            assert_eq!(person.session().in_hand(), None);
            assert_eq!(person.session().project(), &before, "{tool} at {size}");
        }
    }
}

/// One click is enough, and one undo brings the point back.
#[test]
fn a_click_that_is_meant_deletes_and_one_undo_brings_it_back() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let before = person.session().project().clone();
    let count = |person: &Person<'_>| person.session().object().marks.len();
    let all = count(&person);
    for name in ["Delete point", "It went wrong here"] {
        let at = person.find(name);
        person.click_at(at);
        assert!(count(&person) < all, "{name}");
        person.click("Undo");
        assert_eq!(person.session().project(), &before, "{name}");
        person.click("Step: Graph, now");
    }
}

/// The next one in the list moves up to where the pointer is.
#[test]
fn a_double_click_deletes_only_one_of_a_list() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "tape");
    for k in 0..3 {
        let from = tracker_core::geom::Point::new(200.0 + 60.0 * f64::from(k), 60.0);
        let to = from + tracker_core::geom::Point::new(20.0, 90.0);
        person.drag_on_video(from, to);
    }
    let count = |person: &Person<'_>| {
        let window = &person.window;
        let all =
            window.query_all_by(|node| node.label().is_some_and(|l| l.starts_with("Delete Tape")));
        all.count()
    };
    let all = count(&person);
    assert!(all >= 3, "{all}");
    let first = person
        .window
        .query_all_by(|node| node.label().is_some_and(|l| l.starts_with("Delete Tape")))
        .next()
        .unwrap()
        .rect()
        .center();
    person.double_click(first);
    assert_eq!(count(&person), all - 1);
}
