//! A person with the protractor.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use person::sample::{go_to, graph_the_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::native::RULE;
use tracker_core::geom::Point;
use tracker_core::table::Value;

/// The upper end of the rule, for a pivot.
const PIVOT: Point = RULE.1;

fn take(person: &mut Person<'_>, search: &str, key: &str) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text(search);
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some(key));
}

/// An angle, as the table has it in its first and last rows.
fn angle(person: &Person<'_>) -> Value {
    let columns = person.session().tool_columns();
    let column = columns.iter().find(|column| column.name == "Angle 1");
    let column = column.expect("the angle has a column");
    let value = column.value(0).expect("it has a size");
    assert_eq!(column.value(column.len() - 1), Some(value));
    assert!(value.half().is_some_and(|half| half > 0.0 && half < 2.0));
    value
}

/// Degrees anticlockwise from straight down, as seen.
fn from_down(corner: Point, at: Point) -> f64 {
    let line = at - corner;
    line.x.atan2(line.y).to_degrees()
}

#[test]
fn an_arm_is_measured_from_straight_down_with_two_clicks() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take(&mut person, "pendulum", "protractor");
        person.click("From straight down, as for a pendulum");
        let at = Point::new(231.0, 370.0);
        person.click_on_video(PIVOT);
        person.click_on_video(at);
        assert!((angle(&person).value() - from_down(PIVOT, at)).abs() < 0.5);
        assert_eq!(person.session().tool_columns()[0].unit, "°");

        person.click("Unit of Angle 1");
        let turn = angle(&person).value();
        assert!((turn - from_down(PIVOT, at).to_radians()).abs() < 0.01);
        assert_eq!(person.session().tool_columns()[0].unit, "rad");
        for _ in 0..2 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert!(person.session().tool_columns().is_empty());
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().tool_columns()[0].unit, "°");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        person.find("What to draw");
    }
}

#[test]
fn three_clicks_make_an_angle_between_two_arms() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "protractor", "protractor");
    let right = Point::new(231.0, 170.0);
    for at in [RULE.0, PIVOT, right] {
        person.click_on_video(at);
    }
    assert!((angle(&person).value() - 90.0).abs() < 0.5);

    // Turned by hand, and then all of it moved, which changes nothing.
    let (from, to) = (person.on_screen(right), Point::new(231.0, 370.0));
    let to = person.on_screen(to);
    person.drag(from, to);
    assert!((angle(&person).value() - 45.0).abs() < 0.5);
    let middle = person.find("All of Angle 1");
    person.drag(middle, person.on_screen(Point::new(331.0, 250.0)));
    assert!((angle(&person).value() - 45.0).abs() < 0.5);
    let corner = person.find("Angle 1, corner");
    assert!(corner.distance(person.on_screen(PIVOT)) > 50.0);

    for _ in 0..2 {
        person.press_with(Modifiers::COMMAND, Key::Z);
    }
    assert!((angle(&person).value() - 90.0).abs() < 0.5);
    person.click("Delete Angle 1");
    assert!(person.sees("There are no angles yet."));
}

/// No mouse at all.
#[test]
fn an_angle_can_be_measured_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "protractor", "protractor");
    person.tab_to("Video. ");
    let mut at = Point::new(320.0, 240.0);
    for next in [RULE.0, PIVOT, Point::new(131.0, 170.0)] {
        go_to(&mut person, at, next);
        person.press(Key::Enter);
        at = next;
    }
    assert!((angle(&person).value() - 90.0).abs() < 0.1);
    person.tab_to("Angle 1, second arm");
    for _ in 0..10 {
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    }
    assert!((angle(&person).value() - 45.0).abs() < 0.1);
}

#[test]
fn an_angle_is_saved_with_the_project_and_put_in_the_table() {
    let folder = std::env::temp_dir().join(format!("tracker-angle-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (file, table) = (folder.join("throw.motion"), folder.join("throw.csv"));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "protractor", "protractor");
    // A drag is one arm, from the corner that was clicked.
    person.click_on_video(RULE.0);
    person.drag_on_video(PIVOT, Point::new(231.0, 170.0));
    assert!((angle(&person).value() - 90.0).abs() < 0.5);

    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());
    let text = std::fs::read_to_string(&table).unwrap();
    assert!(text.lines().next().unwrap().contains("Angle 1 / °"));
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Someone who changes their mind is not left with half an angle.
#[test]
fn half_an_angle_is_forgotten() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let before = person.session().project().clone();
    take(&mut person, "protractor", "protractor");
    person.click_on_video(RULE.0);
    person.click_on_video(PIVOT);
    person.press(Key::Escape);
    take(&mut person, "protractor", "protractor");
    person.click_on_video(PIVOT);
    assert_eq!(person.session().project(), &before);
    assert!(person.sees("There are no angles yet."));
}
