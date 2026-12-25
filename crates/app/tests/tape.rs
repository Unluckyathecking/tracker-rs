//! A person with the tape measure. Copy this for another tool.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Aim, Session};
use tracker_app::native::RULE;
use tracker_core::analysis::Distance;
use tracker_core::geom::Point;

/// The length of a tape, as the table has it in its first and last rows.
fn length(session: &Session, name: &str) -> f64 {
    let columns = session.tool_columns();
    let column = columns.iter().find(|column| column.name == name);
    let column = column.expect("the tape has a column");
    let value = column.value(0).expect("it has a length");
    assert_eq!(column.value(column.len() - 1), Some(value));
    assert!(value.half().is_some_and(|half| half > 0.0));
    value.value()
}

/// Find it by another name than its own.
fn take_tape(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("ruler");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("tape"));
}

#[test]
fn a_tape_is_drawn_measured_undone_and_left() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_tape(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        assert!((length(person.session(), "Tape 1") - 1.0).abs() < 0.02);
        assert_eq!(person.session().tool_columns()[0].unit, "m");
        person.find("Delete Tape 1");

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().tool_columns().is_empty());
        // Undoing it changed nothing else.
        assert_eq!(person.session().aim(), Aim::InHand);
        assert!(!person.session().object().marks.is_empty());
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert!((length(person.session(), "Tape 1") - 1.0).abs() < 0.02);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        person.find("What to draw");
        assert_eq!(person.session().tool_columns().len(), 1);
    }
}

/// A tape is as wrong as every other length then, unless it is as far away as the line.
#[test]
fn a_line_at_another_distance_is_said_beside_the_tapes() {
    let doubt = "A tape on something as far away as the line is right as it reads.";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_tape(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        assert!(!person.sees(doubt), "at {size}");
        let (line, motion) = (2.5, 2.0);
        let desk = &mut person.window.state_mut().desk;
        let session = desk.session_mut().unwrap();
        session
            .set_distance(Distance::Other { line, motion })
            .unwrap();
        session.settle();
        person.look();
        let told = person.window.get_by_label_contains(doubt);
        assert!(
            told.accesskit_node()
                .value()
                .unwrap()
                .contains("divide it by about 1.25")
        );
        // The list of tapes scrolls, and ends above this button.
        let (told, play) = (told.rect(), person.window.get_by_label("Play").rect());
        let is_inside = person.window.ctx.content_rect().contains_rect(told);
        assert!(
            is_inside && told.bottom() <= play.top(),
            "{told:?} at {size}"
        );
    }
}

/// No mouse at all.
#[test]
fn a_tape_can_be_used_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("tape");
    person.press(Key::Enter);
    person.tab_to("Video. ");
    go_to(&mut person, Point::new(320.0, 240.0), RULE.0);
    person.press(Key::Enter);
    go_to(&mut person, RULE.0, RULE.1);
    person.press(Key::Enter);
    let before = length(person.session(), "Tape 1");
    assert!((before - 1.0).abs() < 0.01, "{before}");

    person.tab_to("Tape 1, second end");
    for _ in 0..3 {
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    }
    let after = length(person.session(), "Tape 1");
    assert!((after - 230.0 / 260.0).abs() < 0.01, "{after}");
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(length(person.session(), "Tape 1"), before);
}

#[test]
fn leaving_the_tape_gives_the_clicks_back() {
    let mut person = Person::at(LAPTOP_AT_200);
    assert!(person.window.query_by_label("Tools").is_none());
    open_sample(&mut person);
    take_tape(&mut person);
    person.click_on_video(RULE.0);
    // Half a tape is forgotten.
    person.press(Key::Escape);
    assert_eq!(person.session().aim(), Aim::Length);
    person.drag_on_video(RULE.0, RULE.1);
    assert!(person.session().line().is_some());
    assert!(person.session().tool_columns().is_empty());

    take_tape(&mut person);
    person.click("Done");
    assert_eq!(person.session().aim(), Aim::Length);
}

/// Someone with a tape in hand means the tape.
#[test]
fn the_delete_key_takes_no_point_away_while_a_tool_is_in_use() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press(Key::Home);
    let points = person.session().object().marks.len();
    take_tape(&mut person);
    person.press(Key::Delete);
    assert_eq!(person.session().object().marks.len(), points);
    person.press(Key::Escape);
    person.press(Key::Delete);
    assert_eq!(person.session().object().marks.len(), points - 1);
}

#[test]
fn a_tape_is_saved_with_the_project_and_put_in_the_table() {
    let folder = std::env::temp_dir().join(format!("tracker-tape-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (file, table) = (folder.join("throw.motion"), folder.join("throw.csv"));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_tape(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());

    let text = std::fs::read_to_string(&table).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), person.session().analysis().rows.len() + 1);
    assert!(lines[0].contains("Tape 1 / m") && lines[0].contains("± Tape 1 / m (95 %)"));
    assert!(!text.contains("95 %"), "{text}");
    // The window is not there to say it.
    assert!(text.contains("or something nearer to the camera or further away"));
    assert!(text.contains("a scale nearer to the camera or further away than the object"));
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);
    assert_eq!(saved.tools.len(), 1);
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
