//! The unit that a person types is the one they get.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::path::PathBuf;
use tracker_app::model::{Kind, Step, Unit, Way};
use tracker_app::native::RULE;
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::project::Project;

/// The rule in the sample is a metre long.
fn graph_with(person: &mut Person<'_>, length: &str) {
    open_sample(person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text(length);
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Object);
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
}

/// The acceleration that the curve gives, in units of `one` metre.
fn is_gravity(person: &Person<'_>, one: f64) -> bool {
    let fit = person.session().fit().expect("a curve was chosen").1;
    let acceleration = fit.as_ref().unwrap().parameters[2].value;
    (acceleration / (-demo::G * one) - 1.0).abs() < 0.005
}

/// Whether a number is shown in this unit. A line never ends between the two.
fn tells(person: &Person<'_>, unit: &str) -> bool {
    person.sees(&format!(" {unit}").replace(' ', "\u{a0}"))
}

fn folder(name: &str) -> PathBuf {
    let name = format!("tracker-units-{name}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn has_menu(person: &Person<'_>) -> bool {
    person.window.query_by_label("Unit of the graph").is_some()
}

#[test]
fn centimetres_stay_centimetres_from_the_box_to_the_files() {
    let folder = folder("typed");
    for size in [LAPTOP_AT_200, LAPTOP] {
        let file = folder.join(format!("throw-{}.motion", size.x));
        let table = file.with_extension("csv");
        let mut person = Person::at(size);
        graph_with(&mut person, "100 cm");
        assert_eq!(person.session().graph().label, "Position up, y (cm)");
        person.click("Parabola");
        assert!(tells(&person, "cm s⁻²") && is_gravity(&person, 100.0));

        let desk = &mut person.window.state_mut().desk;
        desk.save_to(file.clone());
        desk.save_table_to(table.clone());
        person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());
        let text = std::fs::read_to_string(&table).unwrap();
        let heading = text.lines().next().unwrap();
        for unit in ["cm", "cm s⁻¹", "cm s⁻²"] {
            assert!(heading.contains(&format!("/ {unit}")), "{heading}");
        }
        assert!(!heading.contains("/ m"), "{heading}");

        let mut again = Person::at(size);
        again.drop_file(&file);
        again.wait("the project to open", |p| p.shows_video());
        assert_eq!(again.session().project(), person.session().project());
        assert_eq!(again.session().graph().label, "Position up, y (cm)");
        assert!(tells(&again, "cm s⁻²") && is_gravity(&again, 100.0));
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_unit_can_be_changed_beside_the_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        let before = person.session().project().clone();
        person.click("Unit of the graph");
        person.click("mm");
        assert_eq!(person.session().graph().label, "Position up, y (mm)");
        assert!(tells(&person, "mm s⁻²") && is_gravity(&person, 1000.0));

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
        assert_eq!(person.session().step(), Step::Graph);
        assert!(tells(&person, "m s⁻²") && is_gravity(&person, 1.0));
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().unit(), Some(Unit::Millimetres));
        // The box has it too.
        person.click("Step: Length, done");
        assert_eq!(person.session().length_text, "1000");
        assert_eq!(person.session().length_unit, Unit::Millimetres);
    }
}

#[test]
fn the_unit_can_be_changed_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.tab_to("Unit of the graph");
    person.press(Key::Space);
    person.tab_to("cm");
    person.press(Key::Space);
    assert_eq!(person.session().unit(), Some(Unit::Centimetres));
}

/// A unit typed after the number shows on the menu, and choosing another one there wins.
#[test]
fn the_menu_beside_the_box_has_the_unit_that_counts() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        let shown = unit_shown;
        assert_eq!(shown(&person).as_deref(), Some("m"));
        person.type_text("100 cm");
        assert_eq!(shown(&person).as_deref(), Some("cm"), "at {size}");
        person.click("Unit of length");
        person.click("mm");
        assert_eq!(shown(&person).as_deref(), Some("mm"), "at {size}");
        assert_eq!(person.session().length_text, "100");
        person.press(Key::Enter);
        assert_eq!(person.session().unit(), Some(Unit::Millimetres));
    }
}

fn unit_shown(person: &Person<'_>) -> Option<String> {
    let menu = person.window.get_by_label("Unit of length");
    menu.accesskit_node().value()
}

/// Or the menu would go back to metres by itself, and 30 cm become 30 m.
#[test]
fn a_typed_unit_stays_when_the_number_is_corrected() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("100 mm");
        for shown in ["m", "mm", "mm"] {
            person.press(Key::Backspace);
            assert_eq!(unit_shown(&person).as_deref(), Some(shown), "at {size}");
        }
        assert_eq!(person.session().length_text, "100");
        person.type_text(" cm");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("30");
        assert_eq!(unit_shown(&person).as_deref(), Some("cm"), "at {size}");
        person.press(Key::Enter);
        find_length(&person, "30 cm");
    }
}

/// A comma can mean two things, but the unit after it only one.
#[test]
fn a_unit_after_a_refused_number_is_kept() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1,000 mm");
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Length);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("1000");
    assert_eq!(unit_shown(&person).as_deref(), Some("mm"));
    person.press(Key::Enter);
    find_length(&person, "1000 mm");
}

fn find_length(person: &Person<'_>, length: &str) {
    let scale = person.session().project().calibration.scale;
    let Some(Scale::Line { length: set, .. }) = scale else {
        panic!("no line");
    };
    let unit = person.session().unit().unwrap().symbol();
    assert_eq!(format!("{set} {unit}"), length);
}

/// It is easy to take the menu of the box for a menu of the results.
#[test]
fn another_unit_in_the_box_says_what_it_does() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        person.click("Change the length, 1 m");
        let warning = "1 m becomes 1 cm. Is that right?";
        let elsewhere = "Use the graph's menu to see other units.";
        assert!(!person.sees(warning));
        person.click("Unit of length");
        person.click("cm");
        assert!(person.sees(warning) && person.sees(elsewhere), "at {size}");
        assert_eq!(person.session().unit(), Some(Unit::Metres));
        let right = person.window.get_by_label("Same distance away?").rect();
        assert!(right.right() <= size.x, "{right:?} at {size}");
        // The line really is that long then.
        person.press(Key::Enter);
        find_length(&person, "1 cm");
        assert!(tells(&person, "cm s⁻²") && is_gravity(&person, 1.0));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(tells(&person, "m s⁻²") && is_gravity(&person, 1.0));
        assert_eq!(person.session().unit(), Some(Unit::Metres));
    }
}

/// Its menu and the numbers on both axes have to stay apart.
#[test]
fn the_menu_covers_nothing_of_the_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_with(&mut person, "1000 mm");
        for kind in Kind::ALL {
            let desk = &mut person.window.state_mut().desk;
            desk.session_mut().unwrap().draw(kind, Way::Up);
            person.look();
            let menu = person.window.get_by_label("Unit of the graph").rect();
            let starts = |label: String| label.starts_with("Graph of");
            let graph = person.window.get_by(|n| n.label().is_some_and(starts));
            let graph = graph.rect();
            assert!(menu.right() <= graph.left(), "{menu:?} {graph:?} {size}");
            assert!(menu.top() >= graph.bottom(), "{menu:?} {graph:?} {size}");
            assert!(menu.width() >= 30.0 && menu.height() >= 18.0, "{menu:?}");
        }
    }
}

/// Everything saved until now is in metres, and other programs can write any unit.
#[test]
fn old_projects_and_other_units_open_as_they_were_saved() {
    let folder = folder("old");
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let saved = Project::open(&file).unwrap();
    assert_eq!(saved.calibration.unit, "m");
    for unit in ["m", "inch", "=HYPERLINK(\"x\")"] {
        let mut project = saved.clone();
        project.calibration.unit = unit.into();
        let file = folder.join(format!("{}.motion", unit.len()));
        std::fs::write(&file, project.to_bytes().unwrap()).unwrap();
        let mut person = Person::at(LAPTOP_AT_200);
        person.drop_file(&file);
        person.wait("the project to open", |p| p.shows_video());
        assert_eq!(person.session().project(), &project, "{unit}");
        assert!(!person.session().is_unsaved());
        let label = format!("Position up, y ({unit})");
        assert_eq!(person.session().graph().label, label);
        assert_eq!(has_menu(&person), unit == "m", "{unit}");
        assert!(!person.session().table_text().contains(",=HYPER"));
    }
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A tape keeps its own columns, which have to change with the rest.
#[test]
fn a_tape_is_in_the_same_unit_as_the_graph() {
    let mut person = Person::at(LAPTOP);
    graph_with(&mut person, "100 cm");
    person.click("Tools");
    person.type_text("ruler");
    person.press(Key::Enter);
    person.drag_on_video(RULE.0, RULE.1);
    assert!(person.sees(" cm"));
    person.press(Key::Escape);
    for (unit, one) in [("cm", 100.0), ("mm", 1000.0), ("m", 1.0)] {
        person.click("Unit of the graph");
        person.click(unit);
        let column = &person.session().tool_columns()[0];
        let length = column.value(0).unwrap().value();
        assert!((length / one - 1.0).abs() < 0.02, "{length} {unit}");
        assert_eq!(column.unit, unit);
        let table = person.session().table_text();
        assert!(table.contains(&format!("\"Tape 1 / {unit}\",")), "{table}");
    }
}

#[test]
fn no_graph_is_spoken_of_before_there_is_one() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click("Change the length, 1 m");
    person.click("Unit of length");
    person.click("cm");
    assert!(person.sees("1 m becomes 1 cm. Is that right?"));
    assert!(!person.sees("Use the graph's menu"));
}
