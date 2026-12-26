//! A person who works out a column of their own.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::{Aim, Session};
use tracker_core::table::Column;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

fn column<'a>(session: &'a Session, name: &str) -> &'a Column {
    let mut columns = session.tool_columns().iter();
    let found = columns.find(|column| column.name == name);
    found.unwrap_or_else(|| panic!("no {name}"))
}

/// The sample is followed, and then the window gets this size.
fn person_with_a_graph(size: Vec2) -> Person<'static> {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.window.set_size(size);
    person.look();
    person
}

fn take_columns(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("formula");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("column"));
}

/// With the keyboard in the box for the name, where it is at the start.
fn type_column(person: &mut Person<'_>, [name, unit, formula]: [&str; 3]) {
    person.type_text(name);
    person.press(Key::Tab);
    person.type_text(unit);
    person.press(Key::Tab);
    person.type_text(formula);
    person.press(Key::Enter);
}

/// No mouse at all.
#[test]
fn kinetic_energy_is_typed_mended_undone_and_left() {
    for size in SIZES {
        let mut person = person_with_a_graph(size);
        take_columns(&mut person);
        type_column(&mut person, ["KE", "J", "0.5*m*v^2"]);
        assert!(person.sees("There is nothing called m."), "at {size}");
        assert!(person.sees("Look at character 5"), "at {size}");
        assert!(person.session().tool_columns().is_empty());

        // The cursor is at the letter that is wrong.
        person.press(Key::Delete);
        person.type_text("0.2");
        person.press(Key::Enter);
        let session = person.session();
        let energies = column(session, "KE");
        assert_eq!(energies.unit, "J");
        let rows = &session.analysis().rows;
        for (row, energy) in rows.iter().zip((0..rows.len()).map(|k| energies.value(k))) {
            let v = row.state.velocity.unwrap().magnitude().value;
            assert!((energy.unwrap().value() - 0.1 * v * v).abs() < 1e-9);
        }
        assert!(person.sees("± "), "at {size}");

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().tool_columns().is_empty());
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().tool_columns().len(), 1);
    }
}

#[test]
fn a_column_is_added_changed_and_deleted_with_clicks() {
    for size in SIZES {
        let mut person = person_with_a_graph(size);
        take_columns(&mut person);
        for (name, text) in [
            ("Column name", "Double"),
            ("Column unit", "m"),
            ("Formula", "2x"),
        ] {
            let field = text_box(&person, name);
            person.click_at(field);
            person.type_text(text);
        }
        person.click("Add column");
        assert_eq!(person.session().tool_columns().len(), 1, "at {size}");
        scroll_to(&mut person, "Change Double");
        person.click("Change Double");
        scroll_to(&mut person, "Save column");
        let field = text_box(&person, "Formula");
        person.click_at(field);
        person.press(Key::End);
        person.type_text(" + 1");
        person.click("Save column");
        let session = person.session();
        let x = session.analysis().rows[3].state.position.x.value;
        let value = column(session, "Double").value(3).unwrap().value();
        assert!((value - 2.0 * x - 1.0).abs() < 1e-9, "at {size}");
        scroll_to(&mut person, "Delete Double");
        person.click("Delete Double");
        assert!(person.session().tool_columns().is_empty());
    }
}

fn text_box(person: &Person<'_>, name: &str) -> eframe::egui::Pos2 {
    use egui_kittest::kittest::Queryable;
    let is_box = |node: &egui_kittest::kittest::AccessKitNode<'_>| {
        node.role() == eframe::egui::accesskit::Role::TextInput
            && node.label().is_some_and(|label| label == name)
    };
    let rect = person.window.get_by(is_box).rect();
    let all = person.window.ctx.content_rect();
    assert!(all.contains_rect(rect), "{name} is cut off: {rect:?}");
    rect.center()
}

/// The panel scrolls when there is little room.
fn scroll_to(person: &mut Person<'_>, name: &str) {
    use egui_kittest::kittest::Queryable;
    person.window.get_by_label(name).scroll_to_me();
    person.look();
}

#[test]
fn it_is_saved_with_the_project_and_put_in_the_table() {
    let folder = tempfile::tempdir().unwrap();
    let (file, table) = (
        folder.path().join("throw.motion"),
        folder.path().join("throw.csv"),
    );
    let mut person = person_with_a_graph(LAPTOP);
    take_columns(&mut person);
    type_column(&mut person, ["m", "kg", "0.2"]);
    let field = text_box(&person, "Column name");
    person.click_at(field);
    type_column(&mut person, ["Kinetic energy", "J", "0.5*m*v^2"]);
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());

    let text = std::fs::read_to_string(&table).unwrap();
    let headings = text.lines().next().unwrap();
    assert!(headings.contains("m / kg"), "{headings}");
    assert!(headings.contains("\"Kinetic energy / J\",\"± Kinetic energy / J\""));
    assert!(!headings.contains("± m / kg"), "{headings}");
    assert!(text.contains("Calculated column: Kinetic_energy = 0.5*m*v^2, with lengths in m."));
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);
    assert_eq!(saved.tools.len(), 1);
}
