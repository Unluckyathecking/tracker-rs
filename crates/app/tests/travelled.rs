//! A person who wants to know how far the object went.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::{Aim, Session};
use tracker_app::native::RULE;
use tracker_core::project::Project;

const NAME: &str = "Distance along the path";
const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

/// Find it by another word than its name.
fn take_it(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("travelled");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("travelled"));
}

/// All the steps between the points, in metres. The sample has next to no noise.
fn steps(session: &Session) -> f64 {
    let marks: Vec<_> = session.object().marks.values().collect();
    let pixels: f64 = marks
        .windows(2)
        .map(|pair| pair[0].pixel.distance(pair[1].pixel))
        .sum();
    pixels / RULE.0.distance(RULE.1)
}

fn last(session: &Session) -> f64 {
    let columns = session.tool_columns();
    assert_eq!((columns.len(), columns[0].name.as_str()), (1, NAME));
    assert_eq!(columns[0].unit, "m");
    let value = columns[0].value(columns[0].len() - 1).unwrap();
    assert!(value.half().is_some_and(|half| half > 0.0));
    value.value()
}

#[test]
fn the_distance_is_read_put_in_the_table_undone_and_left() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        take_it(&mut person);
        assert!(person.sees("Gone since the start: "), "at {size}");
        assert!(person.sees("Whole path, up to "), "at {size}");
        assert!(person.sees("make a path zigzag"), "at {size}");
        assert!(person.session().tool_columns().is_empty());

        person.tab_to("Put it in the table");
        person.click("Put it in the table");
        let (found, steps) = (last(person.session()), steps(person.session()));
        assert!((found - steps).abs() < 0.03 * steps, "{found}, {steps}");

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().tool_columns().is_empty());
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(last(person.session()), found);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(last(person.session()), found);
    }
}

#[test]
fn the_number_is_in_sight_in_every_window() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_it(&mut person);
        let number = person
            .window
            .get_by_label_contains("Gone since the start: ");
        let (number, play) = (number.rect(), person.window.get_by_label("Play").rect());
        let all = person.window.ctx.content_rect();
        assert!(all.contains_rect(number), "{number:?} at {size}");
        assert!(
            number.bottom() <= play.top() || number.left() >= play.right(),
            "{number:?} under {play:?} at {size}"
        );
    }
}

/// No mouse at all.
#[test]
fn it_can_be_used_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_it(&mut person);
    person.tab_to("Put it in the table");
    person.press(Key::Space);
    assert!(last(person.session()) > 0.5);
    person.press(Key::Space);
    assert!(person.session().tool_columns().is_empty());
}

#[test]
fn it_is_saved_with_the_project_and_put_in_the_table() {
    let folder = std::env::temp_dir().join(format!("tracker-path-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (file, table) = (folder.join("throw.motion"), folder.join("throw.csv"));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_it(&mut person);
    person.click("Put it in the table");
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());

    let text = std::fs::read_to_string(&table).unwrap();
    let head = text.lines().next().unwrap();
    assert!(head.contains(&format!("{NAME} / m")), "{head}");
    assert!(head.contains(&format!("± {NAME} / m")), "{head}");
    assert!(text.contains("counted from the first point"));
    assert!(text.contains("small errors make a path zigzag"));
    let saved = Project::open(&file).unwrap();
    assert_eq!(saved, project);
    assert_eq!(saved.tools.len(), 1);
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
