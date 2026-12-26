//! A person who wants the energies of a throw.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::{Aim, Session};
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::table::Column;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

const NAMES: [&str; 3] = [
    "Kinetic energy",
    "Change in potential energy",
    "Kinetic energy and change in potential energy",
];

fn take_energy(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("joule");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("energy"));
}

/// Type into the box with this name, in place of what it says.
fn fill(person: &mut Person<'_>, name: &str, text: &str) {
    person.click(name);
    person.press_with(Modifiers::COMMAND, Key::A);
    if text.is_empty() {
        person.press(Key::Delete);
    } else {
        person.type_text(text);
    }
    person.press(Key::Enter);
}

fn names(session: &Session) -> Vec<&str> {
    let columns = session.tool_columns().iter();
    columns.map(|column| column.name.as_str()).collect()
}

fn column<'a>(session: &'a Session, name: &str) -> &'a Column {
    let mut columns = session.tool_columns().iter();
    columns.find(|c| c.name == name).expect("it is a column")
}

/// The sum is the same all along this throw, which has no air in it.
fn assert_right(session: &Session, mass: f64) {
    let start = demo::place(0.0).y;
    let mut checked = 0;
    for (k, row) in session.analysis().rows.iter().enumerate() {
        let t = demo::time(row.frame);
        let up = 0.5 * demo::G - demo::G * t;
        let kinetic = 0.5 * mass * (1.6 * 1.6 + up * up);
        let potential = mass * 9.81 * (demo::place(t).y - start);
        for (name, real) in NAMES.iter().zip([kinetic, potential, kinetic + potential]) {
            let Some(value) = column(session, name).value(k) else {
                continue;
            };
            // Off by more than its ± once in twenty times, so not all of them fit.
            let most = 2.0 * value.half().unwrap_or(0.0) + 1e-9;
            let off = (value.value() - real).abs();
            assert!(off <= most, "{name} in row {k}: {value:?} but {real}");
            checked += 1;
        }
    }
    assert!(checked > 150, "{checked}");
}

#[test]
fn a_mass_gives_three_energies_that_are_undone_and_left() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_energy(&mut person);
        assert!(names(person.session()).is_empty());
        fill(&mut person, "Mass", "58 g");
        assert_eq!(names(person.session()), NAMES);
        assert_right(person.session(), 0.058);
        assert!(person.sees("Kinetic energy: "), "at {size}");
        assert!(person.sees("cannot tell whether the sum stayed the same"));
        assert!(!person.sees("conserved"));

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(names(person.session()).is_empty());
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(names(person.session()), NAMES);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        // They stay in the table.
        assert_eq!(names(person.session()), NAMES);
    }
}

/// No mouse at all.
#[test]
fn it_can_be_used_with_the_keyboard() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_energy(&mut person);
        person.tab_to("Mass");
        person.type_text("0.058");
        person.press(Key::Tab);
        assert_eq!(names(person.session()), NAMES);
        let narrow = column(person.session(), NAMES[0]).value(30).unwrap();
        person.type_text("5 g");
        // Escape leaves the tool, and keeps what was typed.
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        let wide = column(person.session(), NAMES[0]).value(30).unwrap();
        assert_eq!(wide.value(), narrow.value());
        assert!(wide.half() > narrow.half(), "{wide:?} {narrow:?}");
    }
}

#[test]
fn what_cannot_be_read_stays_in_its_box_with_the_reason() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_energy(&mut person);
        fill(&mut person, "Mass", "58 lb");
        assert!(person.sees("Type a mass above zero"), "at {size}");
        assert!(names(person.session()).is_empty());
        fill(&mut person, "Mass", "58 g");
        assert!(!person.sees("Type a mass above zero"));
        fill(&mut person, "± on this mass", "1");
        assert!(person.sees("smaller than the mass"));
        assert_eq!(names(person.session()), NAMES);
        fill(&mut person, "± on this mass", "1 g");
        assert!(!person.sees("smaller than the mass"));
    }
}

#[test]
fn without_a_known_length_it_says_what_to_do() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Tools");
    person.type_text("energy");
    assert!(person.sees("Set a known length first"));
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), None);
}

#[test]
fn turned_axes_leave_only_kinetic_energy_until_the_user_says_which_way_is_up() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let desk = &mut person.window.state_mut().desk;
        let session = desk.session_mut().unwrap();
        session.turn_axes(0.2);
        session.settle();
        take_energy(&mut person);
        fill(&mut person, "Mass", "58 g");
        assert_eq!(names(person.session()), [NAMES[0]]);
        assert!(person.sees("there is no potential energy"));
        assert!(!person.sees("the sum changed by"));
        scroll_to(&mut person, "y is straight up");
        person.click("y is straight up");
        assert_eq!(names(person.session()), NAMES);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(names(person.session()), [NAMES[0]]);
    }
}

/// The panel is longer than a small window.
fn scroll_to(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
    person.look();
}

#[test]
fn it_is_saved_with_the_project_and_put_in_the_table() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("throw.motion");
    let table = folder.path().join("throw.csv");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_energy(&mut person);
    fill(&mut person, "Mass", "58 g");
    fill(&mut person, "± on this mass", "1 g");
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());

    let text = std::fs::read_to_string(&table).unwrap();
    let heading = text.lines().next().unwrap();
    for symbol in ["Ek / J", "ΔEp / J", "(Ek + ΔEp) / J"] {
        assert!(heading.contains(symbol), "{heading}");
        assert!(heading.contains(&format!("± {symbol}")), "{heading}");
    }
    assert!(!text.contains("95 %"), "{text}");
    // The window is not there to say it.
    assert!(text.contains("Energy: worked out with a mass of 0.058 ± 0.001 kg."));
    assert!(text.contains("takes the worst case"));
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);
    assert_eq!(saved.tools.len(), 1);
}

/// Two balls, and a mass for each.
#[test]
fn each_object_has_its_own_mass() {
    let folder = tempfile::tempdir().unwrap();
    let places = |t: f64| {
        [
            Point::new(120.0 + 330.0 * t, 200.0),
            Point::new(500.0 - 210.0 * t, 330.0),
        ]
    };
    let clip = balls::two_balls(folder.path(), 40, places);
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

    let kinetic = |person: &Person<'_>| {
        let value = column(person.session(), NAMES[0]).value(20).unwrap();
        value.value()
    };
    take_energy(&mut person);
    fill(&mut person, "Mass of Object B", "2");
    let real = 0.7_f64.powi(2);
    assert!((kinetic(&person) - real).abs() < 0.05);
    assert!(person.sees("All this is for Object B only"));
    person.press(Key::Escape);

    person.click("Object A");
    assert!(names(person.session()).is_empty(), "it has no mass yet");
    take_energy(&mut person);
    fill(&mut person, "Mass of Object A", "0.5");
    let real = 0.25 * 1.1_f64.powi(2);
    assert!((kinetic(&person) - real).abs() < 0.05);
}
