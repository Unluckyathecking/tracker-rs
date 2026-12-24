//! A person reading a part of the graph.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Rect, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Kind, Way};

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, way);
    person.look();
}

fn graph(person: &Person<'_>) -> Rect {
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = person
        .window
        .get_by(|node| node.label().is_some_and(is_graph));
    graph.rect()
}

/// The text that has this in it.
fn text(person: &Person<'_>, part: &str) -> String {
    let node = person.window.get_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && text.contains(part)
    });
    node.accesskit_node().value().unwrap()
}

/// Which part is being read, such as `0.10 s to 0.45 s, 22 points`.
fn stretch(person: &Person<'_>) -> String {
    let node = person.window.get_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && text.contains(" to ") && text.ends_with(" points")
    });
    node.accesskit_node().value().unwrap()
}

/// A number and its uncertainty, from `Area = 0.12 ± 0.01 m`.
fn number(person: &Person<'_>, name: &str) -> (f64, f64) {
    let text = text(person, &format!("{name} = "));
    let plain = text.replace('\u{a0}', " ").replace('−', "-");
    let words: Vec<&str> = plain.split(' ').collect();
    assert_eq!(words[3], "±", "{text}");
    (words[2].parse().unwrap(), words[4].parse().unwrap())
}

#[test]
fn a_part_dragged_over_gives_its_gradient_and_area() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Velocity, Way::Up);
        person.click("Read a part");
        let whole = stretch(&person);
        let rows = &person.session().analysis().rows;
        let height = |row: usize| rows[row].state.position.y.value;
        let moved = height(rows.len() - 1) - height(0);
        let (area, half) = number(&person, "Area");
        assert!((area - moved).abs() < half, "{area} ± {half}, not {moved}");

        let (all, before) = (graph(&person), person.session().frame());
        let at = |part: f32| all.left_center().lerp(all.right_center(), part);
        person.drag(at(0.3), at(0.7));
        assert_ne!(stretch(&person), whole);
        // It has gone along in the clip too.
        assert_ne!(person.session().frame(), before);
        let (g, half) = number(&person, "Gradient");
        assert!((g + 9.81).abs() < half.max(0.2), "{g} ± {half}");

        person.click("Whole graph");
        assert_eq!(stretch(&person), whole);
        person.click("Stop reading");
        assert!(!person.sees("Area = "));
        person.find("Straight line");
    }
}

#[test]
fn a_plain_drag_and_a_click_choose_no_part() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let all = graph(&person);
    let at = |part: f32| all.left_center().lerp(all.right_center(), part);
    person.drag(at(0.3), at(0.7));
    let after = person.session().frame();
    person.click("Read a part");
    let whole = stretch(&person);
    assert_eq!(person.session().frame(), after);
    let at = graph(&person).center();
    person.click_at(at);
    assert_ne!(person.session().frame(), after);
    assert_eq!(stretch(&person), whole);
}

/// No mouse at all.
#[test]
fn a_part_can_be_chosen_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.tab_to("Read a part");
    person.press(Key::Enter);
    let whole = stretch(&person);
    person.tab_to("Start of the part to read");
    person.press(Key::ArrowRight);
    let less = stretch(&person);
    assert_ne!(less, whole);
    person.press(Key::ArrowLeft);
    assert_eq!(stretch(&person), whole);
    person.tab_to("Stop reading");
    person.press(Key::Enter);
    assert!(!person.sees("Area = "));
}
