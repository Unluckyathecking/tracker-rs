//! A person looks through the list of tools.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use egui_kittest::kittest::Queryable;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};

/// The tools whose names can be read without scrolling, and that lie apart.
fn in_sight(person: &Person<'_>) -> usize {
    let close = person.window.get_by_label("Close").rect();
    let search = person.window.get_by_label("Find a tool").rect();
    let tools = tracker_app::tools::all();
    let mut rects = Vec::new();
    for tool in &tools {
        for button in person.window.query_all_by_label(tool.name()) {
            let rect = button.rect();
            if rect.top() >= search.bottom() && rect.bottom() <= close.top() {
                rects.push(rect);
            }
        }
    }
    for (i, one) in rects.iter().enumerate() {
        assert!(rects[i + 1..].iter().all(|r| !r.intersects(*one)));
    }
    rects.len()
}

/// Only one showed in the smallest window, and nine of eleven on a laptop.
#[test]
fn many_tools_are_seen_at_once() {
    let all = tracker_app::tools::all().len();
    for (size, least) in [(SMALLEST, 4), (LAPTOP_AT_200, 5), (LAPTOP, all)] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Tools");
        let seen = in_sight(&person);
        person::tell(&format!("TOOLS {seen} of {all} at {size}"));
        assert!(seen >= least, "{seen} at {size}");
        person.click("Close");
    }
}

#[test]
fn typing_goes_to_the_box_to_search_in() {
    for size in [SMALLEST, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Tools");
        person.type_text("tape");
        assert!(person.window.query_by_label("Tape measure").is_some());
        let other = person.window.query_by_label("Data table");
        assert!(other.is_none(), "nothing was typed at {size}");
    }
}
