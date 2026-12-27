//! A person who changes points in the data table, with the mouse and with the keyboard alone.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Role, Vec2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_core::demo;
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

fn open_table<'a>(size: Vec2) -> Person<'a> {
    let mut person = Person::at(size);
    graph_the_sample(&mut person);
    person.press(Key::Home);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("data table");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("table"));
    person
}

/// The rows in sight, from the top.
fn rows(person: &Person<'_>) -> Vec<(String, Rect)> {
    let is_row = |node: &AccessKitNode<'_>| node.role() == Role::Row;
    let rows = person.window.query_all_by(is_row).map(|node| {
        let label = node.accesskit_node().label().unwrap();
        (label, node.rect())
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    rows
}

fn click_holding(person: &mut Person<'_>, at: Pos2, held: Modifiers) {
    // What is said beside the pointer goes along with it, as it does for a hand.
    person.window.event(Event::PointerMoved(at));
    person.window.run_steps(2);
    person.window.event(Event::ModifiersChanged(held));
    for pressed in [true, false] {
        person.window.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: held,
        });
    }
    person.window.step();
    person
        .window
        .event(Event::ModifiersChanged(Modifiers::NONE));
    person.look();
}

/// Choose something in a menu with the keyboard alone.
fn choose(person: &mut Person<'_>, name: &str) {
    person.tab_to("Edit");
    person.press(Key::Enter);
    person.tab_to(name);
    person.press(Key::Enter);
}

/// Every control with these names can be read whole inside the window.
fn all_in_sight(person: &Person<'_>, names: &[&str], size: Vec2) {
    let window = Rect::from_min_size(Pos2::ZERO, size);
    for name in names {
        let starts = |node: &AccessKitNode<'_>| {
            let label = node.label().or_else(|| node.value());
            label.is_some_and(|label| label.starts_with(name))
        };
        let found = person.window.query_all_by(starts);
        let rects: Vec<Rect> = found.map(|node| node.rect()).collect();
        assert!(!rects.is_empty(), "{name} at {size}");
        for rect in rects {
            assert!(window.contains_rect(rect), "{name}: {rect:?} at {size}");
        }
    }
}

fn is_done_by_undo(person: &mut Person<'_>, before: &Project) {
    let after = person.session().project().clone();
    assert_ne!(&after, before);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project(), before);
    person.press_with(Modifiers::COMMAND, Key::Y);
    assert_eq!(person.session().project(), &after);
}

#[test]
fn a_note_is_written_with_the_keyboard_alone() {
    for size in SIZES {
        let mut person = open_table(size);
        person.press(Key::ArrowDown);
        person.press(Key::ArrowDown);
        let before = person.session().project().clone();
        choose(&mut person, "Write a note at frame 2");
        person.type_text("leaves the hand");
        all_in_sight(
            &person,
            &["Your note at frame 2", "Keep note", "Cancel"],
            size,
        );
        person.press(Key::Enter);
        assert_eq!(person.session().note(2), Some("leaves the hand"));
        // Enter was for the form, and the keys are for the rows again.
        assert_eq!(person.session().frame(), 2);
        assert!(rows(&person)[2].0.contains("My note: leaves the hand"));
        assert!(person.sees("Your note at frame 2 is kept."), "at {size}");
        // Its column comes into sight by itself.
        person.window.run_steps(60);
        let heading = person.window.get_by_label("My note").rect();
        assert!(heading.width() > 50.0, "{heading:?} at {size}");
        all_in_sight(&person, &["My note"], size);
        assert!(person.session().table_text().contains("leaves the hand"));
        person.press(Key::ArrowDown);
        assert_eq!(person.session().frame(), 3);
        is_done_by_undo(&mut person, &before);

        // Escape closes the form and not the table.
        person.press(Key::ArrowUp);
        choose(&mut person, "Change the note at frame 2");
        person.type_text("something else");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), Some("table"));
        assert_eq!(person.session().note(2), Some("leaves the hand"));
    }
}

#[test]
fn a_note_is_changed_and_taken_away_with_the_mouse() {
    for size in SIZES {
        let mut person = open_table(size);
        let at = rows(&person)[1].1.center();
        person.click_at(at);
        person.click("Edit");
        person.click("Write a note at frame 1…");
        person.type_text("=1+1");
        person.click("Keep note");
        assert_eq!(person.session().note(1), Some("=1+1"));
        assert!(!person.session().table_text().contains(",=1+1"));
        person.click("Edit");
        person.click("Change the note at frame 1…");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.press(Key::Delete);
        person.click("Keep note");
        assert_eq!(person.session().note(1), None);
        assert!(person.sees("Your note at frame 1 is gone."));
    }
}

#[test]
fn a_position_is_typed_with_the_keyboard_alone() {
    for size in SIZES {
        let mut person = open_table(size);
        for _ in 0..4 {
            person.press(Key::ArrowDown);
        }
        let before = person.session().project().clone();
        assert!(!person.session().analysis().rows[4].by_hand);
        choose(&mut person, "Type the position at frame 4");
        let names = ["Position", "x in m", "y in m", "± in m", "Place it here"];
        all_in_sight(&person, &names, size);
        for name in ["x in m", "y in m", "± in m"] {
            // Room for a number such as -12.3456.
            let is_field = |n: &AccessKitNode<'_>| n.label().as_deref() == Some(name);
            let field = person.window.get_by(is_field).rect();
            assert!(field.width() > 90.0, "{name}: {field:?} at {size}");
        }
        // What cannot be read is refused in words, and the form stays.
        let retype = |person: &mut Person<'_>, text: &str| {
            person.press_with(Modifiers::COMMAND, Key::A);
            person.type_text(text);
        };
        for (text, why) in [
            ("left", "x has to be a number"),
            ("900", "That is outside the picture."),
        ] {
            retype(&mut person, text);
            person.press(Key::Enter);
            assert!(person.sees(why), "{why} at {size}");
            all_in_sight(&person, &[why, "Place it here", "Cancel"], size);
        }
        assert_eq!(person.session().project(), &before);
        retype(&mut person, "0.2");
        person.press(Key::Tab);
        retype(&mut person, "0,1");
        person.press(Key::Tab);
        retype(&mut person, "0.05");
        person.press(Key::Enter);
        let row = person.session().analysis().rows[4];
        let at = row.state.position;
        assert!((at.x.value - 0.2).abs() < 1e-9 && (at.y.value - 0.1).abs() < 1e-9);
        assert!(row.by_hand);
        assert!(person.sees("now counts as placed by hand"), "at {size}");
        assert!(rows(&person).iter().any(|row| {
            row.0.starts_with("Frame: 4,") && row.0.contains("Placed by hand: yes")
        }));
        is_done_by_undo(&mut person, &before);
    }
}

#[test]
fn single_rows_and_ranges_are_chosen_with_the_mouse() {
    for size in SIZES {
        let mut person = open_table(size);
        // More rows come into sight without the notes.
        if person.sees("Numbers are rounded here") {
            person.click("Notes");
        }
        let shown = rows(&person);
        click_holding(&mut person, shown[0].1.center(), Modifiers::NONE);
        click_holding(&mut person, shown[2].1.center(), Modifiers::COMMAND);
        person.find("Copy 2 rows");
        click_holding(&mut person, shown[0].1.center(), Modifiers::COMMAND);
        person.find("Copy all");
        click_holding(&mut person, shown[1].1.center(), Modifiers::SHIFT);
        person.find("Copy 3 rows");
        click_holding(&mut person, shown[1].1.center(), Modifiers::COMMAND);
        person.find("Copy 2 rows");

        let before = person.session().project().clone();
        person.click("Edit");
        person.click("Leave out 2 points");
        let left_out = &person.session().object().left_out;
        assert_eq!(left_out.iter().copied().collect::<Vec<_>>(), [0, 2]);
        assert!(person.sees("2 points were left out of the results."));
        // They are still chosen, to be taken back.
        person.click("Edit");
        person.click("Take back 2 points");
        assert_eq!(person.session().project(), &before);
        assert!(person.sees("2 points count again."));

        person.click("Edit");
        person.click("Delete 2 points…");
        all_in_sight(&person, &["Delete 2 points?", "Delete", "Cancel"], size);
        assert_eq!(person.session().project(), &before, "it asks first");
        person.click("Cancel");
        assert_eq!(person.session().project(), &before);
        person.click("Edit");
        person.click("Delete 2 points…");
        person.window.run_steps(20);
        person.click("Delete");
        assert_eq!(person.session().object().marks.len(), demo::FRAMES - 2);
        is_done_by_undo(&mut person, &before);
    }
}

#[test]
fn single_rows_and_ranges_are_chosen_with_the_keyboard_alone() {
    for size in SIZES {
        let mut person = open_table(size);
        let before = person.session().project().clone();
        // Rows 1 and 2 together, then 5 by itself.
        person.press(Key::ArrowDown);
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        for _ in 0..3 {
            person.press_with(Modifiers::COMMAND, Key::ArrowDown);
        }
        person.find("Copy 2 rows");
        person.press(Key::Space);
        person.find("Copy 3 rows");
        assert!(!person.session().is_playing());

        choose(&mut person, "Move 3 points");
        all_in_sight(
            &person,
            &["Move 3 points", "x in m", "Move", "Cancel"],
            size,
        );
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0.05");
        person.press(Key::Enter);
        assert!(person.sees("3 points were moved."), "at {size}");
        let after = person.session().analysis().rows.iter();
        let by_hand: Vec<usize> = after.filter(|row| row.by_hand).map(|r| r.frame).collect();
        assert_eq!(by_hand, [1, 2, 5]);
        is_done_by_undo(&mut person, &before);
        person.press_with(Modifiers::COMMAND, Key::Z);

        // The key asks first as well, and Escape says no.
        person.press(Key::Home);
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        person.press(Key::Delete);
        assert!(person.sees("Delete 2 points?"));
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), Some("table"));
        assert_eq!(person.session().project(), &before);
        person.press_with(Modifiers::COMMAND, Key::A);
        person.press(Key::Delete);
        let all = format!("Delete {} points?", demo::FRAMES);
        assert!(person.sees(&all), "{all}");
        person.press(Key::Escape);
        person.press(Key::Home);
        person.press(Key::Delete);
        person.press(Key::Enter);
        assert_eq!(person.session().object().marks.len(), demo::FRAMES - 1);
        is_done_by_undo(&mut person, &before);
    }
}

/// The buttons stand on one line, and the menu is whole.
#[test]
fn the_menu_fits_at_every_size() {
    for size in SIZES {
        let mut person = open_table(size);
        let edit = person.find("Edit").y;
        assert_eq!(edit, person.find("Columns").y, "at {size}");
        // Nothing may move under the pointer while rows are being chosen.
        let before = rows(&person)[0].1;
        person.press_with(Modifiers::COMMAND, Key::A);
        assert_eq!(rows(&person)[0].1, before, "at {size}");
        person.click("Edit");
        let names = [
            "Write a note at",
            "Type the position",
            "Move",
            "Leave out",
            "Delete",
        ];
        all_in_sight(&person, &names, size);
    }
}
