//! A person reading a part of the graph.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Pos2, Rect, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST, tell};
use tracker_app::model::{Aim, Kind, Way};
use tracker_core::fit::Model;
use tracker_core::geom::Point;

const START: &str = "Start of the part to read";

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, way);
    person.look();
}

fn start(person: &mut Person<'_>) {
    person.click("Tools");
    // A small window has no room for the whole list.
    person.type_text("gradient");
    person.click("Gradient and area");
    assert_eq!(person.session().in_hand(), Some("gradient"));
}

/// A place on the graph, by how far along it is.
fn along(person: &Person<'_>, part: f32) -> Pos2 {
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = person
        .window
        .get_by(|node| node.label().is_some_and(is_graph));
    let graph = graph.rect();
    graph.left_center().lerp(graph.right_center(), part)
}

/// The text that has this in it, which must be all inside the window. Lines cannot end at
/// some of its spaces, but they read the same.
fn text(person: &Person<'_>, part: &str) -> String {
    let node = person.window.get_by(|node| {
        let text = node.value().unwrap_or_default().replace('\u{a0}', " ");
        node.role() == Role::Label && text.contains(part)
    });
    let (rect, all): (Rect, Rect) = (node.rect(), person.window.ctx.content_rect());
    assert!(all.contains_rect(rect), "{part}: {rect:?}");
    node.accesskit_node().value().unwrap()
}

fn stretch(person: &Person<'_>) -> String {
    text(person, "Part from ")
}

/// A number and its uncertainty, from `Area = 0.12 ± 0.01 m`.
fn number(person: &Person<'_>, name: &str) -> (f64, f64) {
    let text = text(person, &format!("{name} = "));
    let plain = text.replace('\u{a0}', " ").replace('−', "-");
    let (_, plain) = plain.split_once(" = ").unwrap();
    let words: Vec<&str> = plain.split(' ').collect();
    assert_eq!(words[1], "±", "{text}");
    (words[0].parse().unwrap(), words[2].parse().unwrap())
}

/// As a pixel on the screen of the laptop.
fn assert_graph_is_large(person: &Person<'_>, what: &str) {
    let height = LAPTOP.x / person.window.ctx.content_rect().width() * person.graph_height();
    tell(&format!("graph while reading, {what}: {height}"));
    assert!(height >= 250.0, "{height}, {what}");
}

#[test]
fn a_part_dragged_over_gives_its_gradient_and_area() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Velocity, Way::Up);
        let before = person.did.len();
        start(&mut person);
        let whole = stretch(&person);
        let at = person.session().frame();
        person.drag(along(&person, 0.3), along(&person, 0.7));
        // The list, a word to find it by, the tool and the drag.
        assert_eq!(person.did.len(), before + 4);
        assert_ne!(stretch(&person), whole);
        // It has gone along in the clip too.
        assert_ne!(person.session().frame(), at);
        let (g, half) = number(&person, "Gradient");
        assert!((g + 9.81).abs() < half.max(0.2), "{g} ± {half}");
        let (area, _) = number(&person, "Area");
        let (average, _) = number(&person, "Average over time");
        assert_eq!(area < 0.0, average < 0.0);
        // None of them is broken over two lines.
        for name in ["Gradient", "Area", "Average over time"] {
            let starts =
                |text: String| text.replace('\u{a0}', " ").starts_with(name) && text.contains('±');
            let number = person
                .window
                .get_by(|node| node.value().is_some_and(starts) && node.role() == Role::Label);
            let height = number.rect().height();
            assert!(height < 35.0, "{name} at {size}: {height}");
        }
        // Before anybody scrolls.
        text(&person, "The uncertainty does not cover ");
        assert_graph_is_large(&person, &format!("one object at {size}"));

        person.click("Whole graph");
        assert_eq!(stretch(&person), whole);
        person.click("Done");
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert!(!person.sees("Area = "));
        person.find("Straight line");
    }
}

/// The last movement can come together with the release.
#[test]
fn a_drag_heard_late_goes_all_the_way() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    start(&mut person);
    let (from, to) = (along(&person, 0.2), along(&person, 0.8));
    person.drag(from, to);
    let part = stretch(&person);
    person.click("Whole graph");
    person.drag_heard_late(from, to);
    assert_eq!(stretch(&person), part);

    let handle = person.find(START);
    person.drag(handle, along(&person, 0.5));
    let moved = stretch(&person);
    assert_ne!(moved, part);
    person.drag(from, to);
    person.drag_heard_late(handle, along(&person, 0.5));
    assert_eq!(stretch(&person), moved);
}

#[test]
fn a_plain_drag_and_a_click_choose_no_part() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.drag(along(&person, 0.3), along(&person, 0.7));
    let after = person.session().frame();
    start(&mut person);
    let whole = stretch(&person);
    assert_eq!(person.session().frame(), after);
    person.click_at(along(&person, 0.5));
    assert_ne!(person.session().frame(), after);
    assert_eq!(stretch(&person), whole);
}

/// No mouse at all.
#[test]
fn a_part_can_be_chosen_with_the_keyboard() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.tab_to("Tools");
        person.press(Key::Enter);
        person.type_text("gradient");
        person.press(Key::Enter);
        let whole = stretch(&person);
        person.tab_to(START);
        person.press(Key::ArrowRight);
        assert_ne!(stretch(&person), whole);
        person.press(Key::ArrowLeft);
        assert_eq!(stretch(&person), whole);
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        person.find("Straight line");
    }
}

/// Its numbers and its line are put away, and are back afterwards.
#[test]
fn a_part_is_not_taken_for_the_curve() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        let handle = "Start of the fitted part";
        person.find(handle);
        start(&mut person);
        assert!(person.window.query_by_label(handle).is_none());
        assert!(person.window.query_by_label("Parabola").is_none());
        // A throw is not straight.
        text(&person, "No gradient: This part is not straight.");
        person.press(Key::Escape);
        person.find(handle);
        let chosen = person.session().curve_chosen().unwrap();
        assert_eq!(chosen.model, Model::Parabola);
    }
}

#[test]
fn places_to_check_are_told_beside_the_numbers() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        assert!(!person.session().to_check().is_empty());
        draw(&mut person, Kind::Velocity, Way::Up);
        start(&mut person);
        // At least its first sentence is in sight, above the whole note if there is little
        // room.
        let notes = person.window.query_all_by_label_contains("Note: ");
        let top = notes
            .map(|note| note.rect())
            .min_by(|a, b| a.top().total_cmp(&b.top()));
        assert!(person.window.ctx.content_rect().contains_rect(top.unwrap()));
        number(&person, "Gradient");
        let all = person.window.query_all_by_label_contains("This part uses ");
        assert_eq!(all.count(), 1, "at {size}");
    }
}

/// They roll along at 1.1 m/s, and back at 0.7 m/s.
#[test]
fn each_object_has_its_own_numbers() {
    let places = |t: f64| {
        [
            Point::new(120.0 + 330.0 * t, 200.0),
            Point::new(500.0 - 210.0 * t, 330.0),
        ]
    };
    let folder = std::env::temp_dir().join(format!("reading-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let clip = balls::two_balls(&folder, 40, places);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        person.drop_file(&clip);
        person.wait("the clip to open", |p| p.shows_video());
        person.drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
        person.type_text("1");
        person.press(Key::Enter);
        person.click_the_circle_at(places(0.0)[0]);
        person.wait("tracking to end", |p| p.is_tracked());
        person.click("Add another object");
        person.click_the_circle_at(places(0.0)[1]);
        person.wait("tracking to end", |p| p.is_tracked());
        draw(&mut person, Kind::Position, Way::Across);
        for (object, speed) in [(1, -0.7), (0, 1.1), (1, -0.7)] {
            let desk = &mut person.window.state_mut().desk;
            desk.session_mut().unwrap().choose_object(object);
            person.look();
            start(&mut person);
            let (gradient, half) = number(&person, "Gradient");
            assert!((gradient - speed).abs() < half.max(0.02), "{gradient}");
            assert_graph_is_large(&person, &format!("two objects at {size}"));
        }
        person.press(Key::Escape);
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Everything can be reached there, if only by scrolling.
#[test]
fn the_smallest_window_still_shows_the_numbers() {
    let mut person = Person::at(SMALLEST);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Velocity, Way::Up);
    start(&mut person);
    number(&person, "Gradient");
    number(&person, "Area");
    person.find("Done");
}
