//! A person taking the points in a part of the graph together.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Pos2, Rect, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST, tell};
use tracker_app::model::{Aim, Kind, Way};
use tracker_core::geom::Point;

const START: &str = "Start of the part to sum up";
const CHANGES: &str = "No spread or standard error: the values change with time";

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, way);
    person.look();
}

fn start(person: &mut Person<'_>) {
    person.click("Tools");
    // A small window has no room for the whole list.
    person.type_text("statistics");
    person.click("Statistics");
    assert_eq!(person.session().in_hand(), Some("statistics"));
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

/// The text that has this in it, and where it is. Lines cannot end at some of its spaces, but
/// they read the same.
fn find(person: &Person<'_>, part: &str) -> (String, Rect) {
    let node = person.window.get_by(|node| {
        let text = node.value().unwrap_or_default().replace('\u{a0}', " ");
        node.role() == Role::Label && text.contains(part)
    });
    let text = node.accesskit_node().value().unwrap();
    (text.replace('\u{a0}', " "), node.rect())
}

/// The same, which must be all inside the window.
fn text(person: &Person<'_>, part: &str) -> String {
    let (text, rect) = find(person, part);
    let all: Rect = person.window.ctx.content_rect();
    assert!(all.contains_rect(rect), "{part}: {rect:?}");
    text
}

fn stretch(person: &Person<'_>) -> String {
    text(person, " points, from ")
}

/// A number and its uncertainty, from `Mean = 0.12 ± 0.01 m`, with its unit.
fn number(person: &Person<'_>, name: &str) -> (f64, f64, String) {
    let text = text(person, &format!("{name} = ")).replace('−', "-");
    let words: Vec<&str> = text.split(' ').collect();
    assert_eq!(words[3], "±", "{text}");
    let [value, half] = [words[2], words[4]].map(|word| word.parse().unwrap());
    (value, half, words[5..].join(" "))
}

/// As a pixel on the screen of the laptop.
fn assert_graph_is_large(person: &Person<'_>, what: &str) {
    let height = LAPTOP.x / person.window.ctx.content_rect().width() * person.graph_height();
    tell(&format!("graph with statistics, {what}: {height}"));
    assert!(height >= 250.0, "{height}, {what}");
}

#[test]
fn a_part_dragged_over_gives_its_numbers() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Velocity, Way::Across);
        start(&mut person);
        let whole = stretch(&person);
        person.drag(along(&person, 0.3), along(&person, 0.7));
        assert_ne!(stretch(&person), whole);
        // It flies along at a steady speed.
        let (mean, _, unit) = number(&person, "Mean");
        let (least, _, _) = number(&person, "Smallest");
        let (most, _, _) = number(&person, "Largest");
        assert!(least < mean && mean < most, "{least} {mean} {most}");
        assert_eq!(unit, "m s⁻¹");
        let (spread, _, unit) = number(&person, "Spread");
        assert!(spread < most - least, "{spread}");
        assert_eq!(unit, "m s⁻¹");
        text(&person, "No standard error: neighbouring points");
        assert!(!person.sees(CHANGES));
        assert_graph_is_large(&person, &format!("at {size}"));

        person.click("Whole graph");
        assert_eq!(stretch(&person), whole);
        person.click("Done");
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert!(!person.sees("Mean = "));
        person.find("Straight line");
    }
}

/// Before anybody scrolls, in the smallest window too.
#[test]
fn a_change_is_told_in_the_place_of_a_spread() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for kind in [Kind::Position, Kind::Velocity] {
            draw(&mut person, kind, Way::Up);
            start(&mut person);
            number(&person, "Mean");
            text(&person, CHANGES);
            for name in ["Spread = ", "Standard error = "] {
                let all = person.window.query_all_by_label_contains(name);
                assert_eq!(all.count(), 0, "{name} at {size}");
            }
            person.press(Key::Escape);
        }
    }
}

/// Everything can be reached there, if only by scrolling.
#[test]
fn the_smallest_window_still_shows_the_numbers() {
    let mut person = Person::at(SMALLEST);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Velocity, Way::Across);
    start(&mut person);
    let whole = stretch(&person);
    person.drag(along(&person, 0.3), along(&person, 0.7));
    assert_ne!(stretch(&person), whole);
    number(&person, "Mean");
    number(&person, "Spread");
    for name in ["No standard error", "Smallest = ", "Largest = "] {
        find(&person, name);
    }
    person.find("Done");
}

/// No mouse at all.
#[test]
fn a_part_can_be_chosen_with_the_keyboard() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.tab_to("Tools");
        person.press(Key::Enter);
        person.type_text("standard deviation");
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

/// One rolls along at 1.1 m/s, and the other back at 0.7 m/s.
#[test]
fn each_object_has_its_own_numbers() {
    let places = |t: f64| {
        [
            Point::new(120.0 + 330.0 * t, 200.0),
            Point::new(500.0 - 210.0 * t, 330.0),
        ]
    };
    let folder = std::env::temp_dir().join(format!("statistics-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let clip = balls::two_balls(&folder, 40, places);
    let mut person = Person::at(LAPTOP);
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
    draw(&mut person, Kind::Velocity, Way::Across);
    for (object, speed) in [(1, -0.7), (0, 1.1), (1, -0.7)] {
        let desk = &mut person.window.state_mut().desk;
        desk.session_mut().unwrap().choose_object(object);
        person.look();
        start(&mut person);
        let (mean, half, _) = number(&person, "Mean");
        assert!((mean - speed).abs() < half.max(0.02), "{mean} ± {half}");
        assert!(!person.sees(CHANGES));
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
