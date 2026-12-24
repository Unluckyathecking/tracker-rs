//! A person with the protractor, and with ends that stick to the ball.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use person::sample::{go_to, graph_the_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::native::RULE;
use tracker_core::demo;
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

fn first_frame(person: &mut Person<'_>) {
    person.press(Key::Home);
    person.wait("the first picture", |p| p.window.state().is_up_to_date());
    assert_eq!(person.session().frame(), 0);
}

fn ball(person: &Person<'_>, frame: usize) -> Point {
    demo::pixel(person.session().clip.time(frame))
}

/// A column, with the frame of each row.
fn column(person: &Person<'_>, name: &str) -> Vec<(usize, Option<Value>)> {
    let session = person.session();
    let columns = session.tool_columns();
    let column = columns.iter().find(|column| column.name == name);
    let column = column.unwrap_or_else(|| panic!("no {name} in {columns:?}"));
    let rows = session.analysis().rows.iter().enumerate();
    rows.map(|(k, row)| (row.frame, column.value(k))).collect()
}

/// Degrees anticlockwise from straight down, as seen.
fn from_down(corner: Point, at: Point) -> f64 {
    let line = at - corner;
    line.x.atan2(line.y).to_degrees()
}

/// Whether every reading holds what is really there, give or take three times what it
/// says for its 95 %.
fn check(person: &Person<'_>, name: &str, real: impl Fn(Point) -> f64) {
    let readings = column(person, name);
    assert!(readings.len() > 30);
    for (frame, reading) in readings {
        let reading = reading.unwrap_or_else(|| panic!("nothing in frame {frame}"));
        let (real, half) = (real(ball(person, frame)), reading.half().unwrap());
        let off = (reading.value() - real).abs();
        assert!(
            half > 0.0 && off < 3.0 * half,
            "{frame}: {reading:?} {real}"
        );
    }
}

#[test]
fn a_ball_is_followed_with_two_clicks() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        first_frame(&mut person);
        take(&mut person, "pendulum", "protractor");
        person.click("From straight down, as for a pendulum");
        person.click_on_video(PIVOT);
        let start = ball(&person, 0);
        person.click_on_video(start);
        check(&person, "Angle 1", |at| from_down(PIVOT, at));
        assert_eq!(person.session().tool_columns()[0].unit, "°");
        assert!(person.sees("It goes along with"));

        person.click("Draw Angle 1 on the graph");
        assert_eq!(person.session().in_hand(), None);
        let points = demo::FRAMES;
        person.find(&format!(
            "Graph of Angle 1 (°) against time, {points} points"
        ));
        take(&mut person, "protractor", "protractor");
        person.click("Unit of Angle 1");
        let turn = column(&person, "Angle 1")[0].1.unwrap().value();
        assert!((turn - from_down(PIVOT, start).to_radians()).abs() < 0.02);
        assert_eq!(person.session().tool_columns()[0].unit, "rad");
        for _ in 0..2 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert!(person.session().tool_columns().is_empty());
        person.press_with(Modifiers::COMMAND, Key::Y);
        check(&person, "Angle 1", |at| from_down(PIVOT, at));
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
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
    let square = |person: &Person<'_>| column(person, "Angle 1")[0].1.unwrap();
    let angle = square(&person);
    assert!((angle.value() - 90.0).abs() < 0.5, "{angle:?}");
    assert!(angle.half().is_some_and(|half| half > 0.0 && half < 2.0));

    // Turned by hand, and then all of it moved, which changes nothing.
    let (from, to) = (person.on_screen(right), Point::new(231.0, 370.0));
    let to = person.on_screen(to);
    person.drag(from, to);
    assert!((square(&person).value() - 45.0).abs() < 0.5);
    let middle = person.find("All of Angle 1");
    person.drag(middle, person.on_screen(Point::new(331.0, 250.0)));
    assert!((square(&person).value() - 45.0).abs() < 0.5);
    let corner = person.find("Angle 1, corner");
    assert!(corner.distance(person.on_screen(PIVOT)) > 50.0);

    for _ in 0..2 {
        person.press_with(Modifiers::COMMAND, Key::Z);
    }
    assert!((square(&person).value() - 90.0).abs() < 0.5);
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
    let angle = |person: &Person<'_>| column(person, "Angle 1")[0].1.unwrap().value();
    assert!((angle(&person) - 90.0).abs() < 0.1);
    person.tab_to("Angle 1, second arm");
    for _ in 0..10 {
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    }
    assert!((angle(&person) - 45.0).abs() < 0.1);
}

#[test]
fn the_end_of_a_tape_sticks_when_dropped_on_the_ball_and_can_be_pulled_off() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    first_frame(&mut person);
    take(&mut person, "ruler", "tape");
    let (start, away) = (ball(&person, 0), Point::new(300.0, 100.0));
    person.drag_on_video(PIVOT, away);
    assert_eq!(person.session().tool_columns().len(), 1);

    let (from, to) = (person.on_screen(away), person.on_screen(start));
    person.drag_slowly(from, to);
    let metre = RULE.0.distance(RULE.1);
    let far = |at: Point| at.distance(PIVOT) / metre;
    check(&person, "Tape 1", far);
    let turn = |at: Point| (PIVOT.y - at.y).atan2(at.x - PIVOT.x).to_degrees();
    check(&person, "Tape 1, direction", turn);

    // It goes along with the ball on the video too.
    for _ in 0..10 {
        person.press(Key::ArrowRight);
    }
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    let frame = person.session().frame();
    let end = person.find("Tape 1, second end");
    assert!(frame > 5 && end.distance(person.on_screen(ball(&person, frame))) < 2.0);

    // Going past it with the keyboard changes nothing.
    let before = person.session().project().clone();
    person.tab_to("Tape 1, second end");
    person.press(Key::Tab);
    assert_eq!(person.session().project(), &before);

    let end = person.find("Tape 1, second end");
    person.drag_slowly(end, end + eframe::egui::vec2(60.0, -40.0));
    assert_eq!(person.session().tool_columns().len(), 1);
    // Pulling it off was one step, and so was putting it on.
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project(), &before);
    person.press_with(Modifiers::COMMAND, Key::Z);
    let lengths = column(&person, "Tape 1");
    let length = lengths[0].1.unwrap().value();
    assert!((length - far(away)).abs() < 0.02);

    person.press_with(Modifiers::COMMAND, Key::Y);
    person.click("Let go of Tape 1");
    assert_eq!(person.session().tool_columns().len(), 1);
}

#[test]
fn how_far_the_ball_went_and_how_large_it_is_can_be_measured() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    first_frame(&mut person);
    take(&mut person, "tape", "tape");
    let start = ball(&person, 0);
    person.click_on_video(start);
    for _ in 0..20 {
        person.press(Key::ArrowRight);
    }
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    let end = ball(&person, person.session().frame());
    person.click_on_video(end);
    let metre = RULE.0.distance(RULE.1);
    let lengths = column(&person, "Tape 1");
    for (_, length) in [lengths[0], lengths[lengths.len() - 1]] {
        assert!((length.unwrap().value() - start.distance(end) / metre).abs() < 0.02);
    }
    assert!(person.window.query_by_label("Let go of Tape 1").is_none());

    let across = Point::new(16.0, 0.0);
    person.drag_on_video(end - across, end + across);
    let width = column(&person, "Tape 2")[0].1.unwrap().value();
    assert!((width - 32.0 / metre).abs() < 0.02, "{width}");
    assert!(person.window.query_by_label("Let go of Tape 2").is_none());
}

#[test]
fn an_angle_that_sticks_is_saved_and_leaves_a_gap_where_a_point_is_left_out() {
    let folder = std::env::temp_dir().join(format!("tracker-angle-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (file, table) = (folder.join("throw.motion"), folder.join("throw.csv"));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    first_frame(&mut person);
    take(&mut person, "protractor", "protractor");
    person.click("From straight down, as for a pendulum");
    let start = ball(&person, 0);
    person.drag_on_video(PIVOT, start);
    check(&person, "Angle 1", |at| from_down(PIVOT, at));

    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());
    let text = std::fs::read_to_string(&table).unwrap();
    assert!(text.lines().next().unwrap().contains("Angle 1 / °"));
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);

    // Without its point in a frame, the end is nowhere.
    let points = person.session().object().marks.len();
    person.press(Key::Escape);
    for _ in 0..4 {
        person.press(Key::ArrowRight);
    }
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    let frame = person.session().frame();
    person.press(Key::Delete);
    assert_eq!(person.session().object().marks.len(), points - 1);
    check(&person, "Angle 1", |at| from_down(PIVOT, at));
    take(&mut person, "protractor", "protractor");
    assert_eq!(person.session().frame(), frame);
    assert!(person.sees("has no point in use in this frame"));
    assert!(person.window.query_by_label("Angle 1, corner").is_some());
    assert!(person.window.query_by_label("Angle 1, arm").is_none());
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
