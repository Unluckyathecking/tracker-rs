//! A person who changes points in the data table, with the mouse and with the keyboard alone.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Role, Vec2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_core::demo;
use tracker_core::notation::{self, Decimal, Notation, Style};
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

/// Open a form, and take the keyboard out of its boxes.
fn leave_the_box(person: &mut Person<'_>, heading: &str) {
    let at = person.find(heading);
    person.click_at(at);
}

fn retype(person: &mut Person<'_>, field: &str, text: &str) {
    let is_field = |n: &AccessKitNode<'_>| n.label().as_deref() == Some(field);
    let at = person.window.get_by(is_field).rect().center();
    person.click_at(at);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(text);
}

/// The place goes to the frame that the form names, whatever the video does.
#[test]
fn a_typed_position_goes_to_the_frame_that_its_form_names() {
    for size in SIZES {
        let mut person = open_table(size);
        for _ in 0..4 {
            person.press(Key::ArrowDown);
        }
        let before = person.session().object().marks.clone();
        person.click("Edit");
        person.click("Type the position at frame 4…");
        leave_the_box(&mut person, "Position at frame 4");
        for key in [Key::ArrowRight, Key::Space, Key::End] {
            person.press(key);
            assert_eq!(person.session().frame(), 4, "{key:?} at {size}");
            assert!(!person.session().is_playing(), "{key:?} at {size}");
        }
        // Nor does the menu that goes to a frame open behind it.
        person.press_with(Modifiers::COMMAND, Key::G);
        assert!(
            !eframe::egui::Popup::is_any_open(&person.window.ctx),
            "at {size}"
        );
        retype(&mut person, "x in m", "0.2");
        person.press(Key::Enter);
        let after = &person.session().object().marks;
        let changed = before.keys().filter(|f| before[*f] != after[*f]);
        assert_eq!(changed.copied().collect::<Vec<_>>(), [4], "at {size}");
    }
}

#[test]
fn a_form_stops_the_video() {
    let mut person = open_table(LAPTOP);
    person.click("Edit");
    person.press(Key::Escape);
    person.click("Play");
    assert!(person.session().is_playing());
    person.click("Edit");
    let starts = |n: &AccessKitNode<'_>| {
        n.label()
            .is_some_and(|l| l.starts_with("Type the position"))
    };
    let at = person.window.get_by(starts).rect().center();
    person.click_at(at);
    assert!(!person.session().is_playing());
    let frame = person.session().frame();
    person.find(&format!("Position at frame {frame}"));
    person.window.run_steps(30);
    assert_eq!(person.session().frame(), frame);
}

/// Moving doubtful places does not make them right, so what takes wrong places away takes
/// these too.
#[test]
fn wrong_places_that_were_moved_together_can_still_be_taken_away() {
    for follows_again in [false, true] {
        let mut person = open_table(LAPTOP);
        assert!(person.session().to_check().contains(&5));
        for _ in 0..5 {
            person.press(Key::ArrowDown);
        }
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        choose(&mut person, "Move 2 points");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0.05");
        person.press(Key::Enter);
        assert!(person.session().object().marks[&6].run.is_none());
        person.press(Key::ArrowUp);
        person.press(Key::ArrowUp);
        person.click("Done");
        assert!(person.session().frame() < 5);
        person.click("It went wrong here");
        assert!(!person.session().object().marks.contains_key(&6));
        if follows_again {
            let frame = person.session().frame();
            person.click_the_circle_at(demo::pixel(person.session().clip.time(frame)));
            person.wait("tracking to end", |p| p.is_tracked());
            assert!(person.session().object().marks[&6].run.is_some());
        }
    }
}

/// The arrows are for the video after a click on it.
fn leave_the_table(person: &mut Person<'_>) {
    let at = person.window.get_by_label("Video").rect().center();
    person.click_at(at);
}

/// Neither the place nor the time of the others changes when an earlier point is typed.
#[test]
fn an_earlier_point_leaves_the_time_of_the_others_alone() {
    let mut person = open_table(LAPTOP);
    for _ in 0..9 {
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    }
    person.press(Key::Delete);
    person.press(Key::Enter);
    let time = |person: &Person<'_>, frame: usize| {
        let rows = &person.session().analysis().rows;
        rows.iter()
            .find(|row| row.frame == frame)
            .unwrap()
            .state
            .time
    };
    let before = [10, 20].map(|frame| time(&person, frame));
    assert_eq!(before[0], 0.0);
    // Its frame has no row, so the video leads there.
    leave_the_table(&mut person);
    for _ in 0..5 {
        person.press(Key::ArrowRight);
    }
    assert_eq!(person.session().frame(), 5);
    choose(&mut person, "Type the position at frame 5");
    for text in ["0.1", "0.1"] {
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text(text);
        person.press(Key::Tab);
    }
    person.click("Place it here");
    assert!(person.session().object().marks.contains_key(&5));
    assert_eq!([10, 20].map(|frame| time(&person, frame)), before);
    assert!(time(&person, 5) < 0.0);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(!person.session().has_own_time_zero());
}

/// While rows are chosen, the keys are about them.
#[test]
fn the_keys_stay_with_the_rows() {
    for size in SIZES {
        let mut person = open_table(size);
        let before = person.session().project().clone();
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        person.click("Copy 3 rows");
        // No key reaches the video through an open menu.
        for key in [Key::PageDown, Key::End] {
            person.press(key);
            assert_eq!(person.session().frame(), 0, "{key:?} at {size}");
        }
        person.click("With points, as in 9.81");
        person.press(Key::Delete);
        assert!(person.sees("Delete 3 points?"), "at {size}");
        assert_eq!(person.session().project(), &before);
        person.press(Key::Escape);
        // The words above the rows are part of the table too.
        let above = person.find("Columns") + Vec2::new(0.0, 30.0);
        person.click_at(above);
        person.press(Key::Space);
        assert!(!person.session().is_playing(), "at {size}");
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        assert_eq!(person.session().frame(), 0);
        // Not even a click on the video changes what Delete is about.
        person.click("Notes");
        person.click("Notes");
        person.press(Key::Delete);
        assert!(person.sees("Delete "), "at {size}");
        assert_eq!(person.session().project(), &before);
    }
}

#[test]
fn a_form_that_undo_has_closed_stays_closed() {
    let mut person = open_table(LAPTOP);
    choose(&mut person, "Write a note at frame 0");
    person.type_text("here");
    person.press(Key::Enter);
    choose(&mut person, "Move the point");
    leave_the_box(&mut person, "Move 1 point");
    person.press_with(Modifiers::COMMAND, Key::Z);
    person.press_with(Modifiers::COMMAND, Key::Y);
    person.window.run_steps(5);
    assert!(!person.sees("Each moves by this much"));
}

/// A click beside the rows takes the keyboard from them, but they still show as chosen.
#[test]
fn nothing_is_deleted_unasked_while_rows_are_chosen() {
    for size in SIZES {
        for beside in [false, true] {
            let mut person = open_table(size);
            let before = person.session().project().clone();
            person.press_with(Modifiers::SHIFT, Key::ArrowDown);
            person.press_with(Modifiers::SHIFT, Key::ArrowDown);
            if beside {
                let at = person.find("Columns") + Vec2::new(0.0, 30.0);
                person.click_at(at);
            } else {
                leave_the_table(&mut person);
            }
            person.press(Key::Delete);
            assert_eq!(person.session().project(), &before, "at {size}");
            assert!(person.sees("Delete 3 points?"), "at {size}");
        }
    }
}

/// The style belongs to the whole program, so to the next test on this thread too.
struct AsUsual;

impl Drop for AsUsual {
    fn drop(&mut self) {
        notation::set(Notation::default());
    }
}

/// With a comma chosen, a position is offered and read with one, and 1.234 is asked about.
#[test]
fn a_position_is_typed_with_a_comma_as_it_is_shown() {
    let _as_usual = AsUsual;
    for size in SIZES {
        notation::set(Notation::default());
        let mut person = open_table(size);
        notation::set_style(Style::with(Decimal::Comma));
        person.look();
        for _ in 0..4 {
            person.press(Key::ArrowDown);
        }
        let before = person.session().project().clone();
        choose(&mut person, "Type the position at frame 4");
        let is_field = |n: &AccessKitNode<'_>| n.label().as_deref() == Some("x in m");
        let offered = person.window.get_by(is_field).value().unwrap();
        assert!(offered.contains(',') && !offered.contains('.'), "{offered}");
        retype(&mut person, "x in m", "1.234");
        person.press(Key::Enter);
        assert!(person.sees("1.234 could mean 1234 or 1,234"), "at {size}");
        assert_eq!(person.session().project(), &before);
        retype(&mut person, "x in m", "0,2");
        person.press(Key::Tab);
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0,125");
        person.press(Key::Tab);
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0,05");
        person.press(Key::Enter);
        let at = person.session().analysis().rows[4].state.position;
        assert!((at.x.value - 0.2).abs() < 1e-9 && (at.y.value - 0.125).abs() < 1e-9);
        is_done_by_undo(&mut person, &before);
    }
}
