//! A person with the protractor.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::{Aim, Session};
use tracker_core::geom::Point;

const CORNER: Point = Point::new(300.0, 300.0);
const RIGHT: Point = Point::new(420.0, 300.0);
const UP: Point = Point::new(300.0, 180.0);
/// 45 degrees from both.
const BETWEEN: Point = Point::new(400.0, 200.0);

/// An angle, as the table has it in its first and last rows.
fn size(session: &Session, name: &str) -> f64 {
    let columns = session.tool_columns();
    let column = columns.iter().find(|column| column.name == name);
    let column = column.expect("the angle has a column");
    assert_eq!(column.unit, "°");
    let value = column.value(0).expect("it has a size");
    assert_eq!(column.value(column.len() - 1), Some(value));
    assert!(value.half().is_some_and(|half| half > 0.0));
    value.value()
}

fn is_about(found: f64, real: f64) {
    assert!((found - real).abs() < 1.0, "{found} for {real}");
}

/// Find it by another word than its name.
fn take_protractor(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("degrees");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("protractor"));
}

fn click_right_angle(person: &mut Person<'_>) {
    for at in [CORNER, RIGHT, UP] {
        person.click_on_video(at);
    }
}

#[test]
fn an_angle_is_placed_measured_moved_undone_and_left() {
    for size_of_window in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size_of_window);
        graph_the_sample(&mut person);
        take_protractor(&mut person);
        assert!(person.sees("Click the corner"), "at {size_of_window}");
        person.click_on_video(CORNER);
        // A double click is a slip.
        person.click_on_video(CORNER);
        assert!(person.sees("Click the end of one arm."));
        person.click_on_video(RIGHT);
        assert!(person.sees("Click the end of the other arm."));
        assert!(person.session().tool_columns().is_empty());
        person.click_on_video(UP);
        is_about(size(person.session(), "Angle 1"), 90.0);
        assert!(person.sees("only if the camera faced the arms squarely"));
        assert!(person.sees("°"));

        person.drag_on_video(UP, BETWEEN);
        is_about(size(person.session(), "Angle 1"), 45.0);
        person.press_with(Modifiers::COMMAND, Key::Z);
        is_about(size(person.session(), "Angle 1"), 90.0);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().tool_columns().is_empty());
        // Undoing it changed nothing else.
        assert_eq!(person.session().aim(), Aim::InHand);
        assert!(!person.session().object().marks.is_empty());
        person.press_with(Modifiers::COMMAND, Key::Y);
        is_about(size(person.session(), "Angle 1"), 90.0);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(person.session().tool_columns().len(), 1);
    }
}

/// The first drag begins at the corner, and the second may begin there too.
#[test]
fn both_arms_can_be_dragged_out() {
    for size_of_window in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size_of_window);
        graph_the_sample(&mut person);
        take_protractor(&mut person);
        person.drag_on_video(CORNER, RIGHT);
        assert!(person.sees("Click the end of the other arm."));
        person.drag_on_video(CORNER, BETWEEN);
        is_about(size(person.session(), "Angle 1"), 45.0);
    }
}

/// The words and the button scroll beside the video, above the buttons that play it.
#[test]
fn the_reading_can_be_seen_and_deleted() {
    for size_of_window in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size_of_window);
        graph_the_sample(&mut person);
        take_protractor(&mut person);
        click_right_angle(&mut person);
        let told = person.window.get_by_label_contains("cannot tell if it did");
        assert!(told.accesskit_node().value().is_some());
        let (told, play) = (told.rect(), person.window.get_by_label("Play").rect());
        let all = person.window.ctx.content_rect();
        assert!(all.contains_rect(told) && told.bottom() <= play.top());
        person.click("Delete Angle 1");
        assert!(person.session().tool_columns().is_empty());
        assert!(person.sees("There are no angles yet."));
    }
}

/// No mouse at all.
#[test]
fn a_protractor_can_be_used_with_the_keyboard() {
    for size_of_window in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size_of_window);
        graph_the_sample(&mut person);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("protractor");
        person.press(Key::Enter);
        person.tab_to("Video. ");
        let mut from = Point::new(320.0, 240.0);
        for at in [CORNER, RIGHT, UP] {
            go_to(&mut person, from, at);
            person.press(Key::Enter);
            from = at;
        }
        let before = size(person.session(), "Angle 1");
        is_about(before, 90.0);

        for (handle, key, real) in [
            ("Angle 1, second end", Key::ArrowRight, 45.0),
            ("Angle 1, first end", Key::ArrowUp, 0.0),
        ] {
            person.tab_to(handle);
            for _ in 0..12 {
                person.press_with(Modifiers::SHIFT, key);
            }
            is_about(size(person.session(), "Angle 1"), real);
        }
        person.tab_to("Angle 1, corner");
        for _ in 0..12 {
            person.press_with(Modifiers::SHIFT, Key::ArrowUp);
        }
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        for _ in 0..3 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert_eq!(size(person.session(), "Angle 1"), before);
    }
}

#[test]
fn leaving_the_protractor_forgets_half_an_angle() {
    let mut person = Person::at(LAPTOP_AT_200);
    open_sample(&mut person);
    take_protractor(&mut person);
    person.click_on_video(CORNER);
    person.click_on_video(RIGHT);
    person.press(Key::Escape);
    assert_eq!(person.session().aim(), Aim::Length);
    take_protractor(&mut person);
    assert!(person.sees("Click the corner of the angle."));
    click_right_angle(&mut person);
    assert_eq!(person.session().tool_columns().len(), 1);
}

#[test]
fn an_angle_is_saved_with_the_project_and_put_in_the_table() {
    let folder = tempfile::tempdir().unwrap();
    let (file, table) = (folder.path().join("a.motion"), folder.path().join("a.csv"));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_protractor(&mut person);
    click_right_angle(&mut person);
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());

    let text = std::fs::read_to_string(&table).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), person.session().analysis().rows.len() + 1);
    assert!(lines[0].contains("Angle 1 / °") && lines[0].contains("± Angle 1 / °"));
    // The window is not there to say it.
    assert!(text.contains("Protractor: These are the real angles only if"));
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);
    assert_eq!(saved.tools.len(), 1);

    let mut later = Person::at(LAPTOP_AT_200);
    later.drop_file(&file);
    later.wait("the project", |p| p.shows_video());
    is_about(size(later.session(), "Angle 1"), 90.0);
}

/// Anybody may have changed the file.
#[test]
fn a_damaged_part_is_refused_and_the_rest_still_works() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_protractor(&mut person);
    click_right_angle(&mut person);
    person.session().project().save(&file).unwrap();
    let sound = std::fs::read_to_string(&file).unwrap();

    let corner = sound.find("\"corner\"").unwrap();
    let number = corner + sound[corner..].find(|c: char| c.is_ascii_digit()).unwrap();
    // Outside the picture, and without its ends.
    let outside = format!("{}-{}", &sound[..number], &sound[number..]);
    let without = sound.replacen("\"ends\"", "\"end\"", 1);
    for (damaged, why) in [
        (outside, "The angles in this project make no sense"),
        (without, "newer version"),
    ] {
        std::fs::write(&file, damaged).unwrap();
        let mut later = Person::at(LAPTOP_AT_200);
        later.drop_file(&file);
        later.wait("the project", |p| p.shows_video());
        let before = later.session().project().clone();
        assert!(later.session().tool_columns().is_empty());
        assert!(!later.session().object().marks.is_empty());
        later.click("Tools");
        later.type_text("protractor");
        assert!(later.sees(why), "{why}");
        let button = later.window.get_by_label("Protractor");
        assert!(button.accesskit_node().is_disabled());
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project(), &before);
    }
}
