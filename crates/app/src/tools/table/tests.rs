//! What the table says, and that a long one is quick.

use super::*;
use crate::model::testing::{opened, place, tracked};
use eframe::egui::{Key, Modifiers, Role, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use std::collections::BTreeSet;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::project::TrackedObject;
use tracker_core::table::{CHECK, Column, Direction, Value};

/// A throw with these frames tracked, one of them left out and one to check, and a column
/// from a tool.
fn throw(frames: &[usize], names: &[&str]) -> Session {
    let mut opened = opened();
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    opened.project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
    opened.project.calibration.unit = "m".into();
    for name in names {
        let mut object = TrackedObject::new(*name);
        let marks = frames.iter().map(|&frame| (frame, tracked(frame, 0, 0)));
        object.marks.extend(marks);
        object.left_out.insert(2);
        object.to_check.insert(6);
        opened.project.objects.push(object);
    }
    let mut session = Session::new(opened);
    let used = session.analysis().rows.iter();
    let twice: Vec<_> = used
        .map(|row| Value::new(2.0 * row.frame as f64, Some(0.25)))
        .collect();
    let twice = Column::numbers("Twice", "", "", twice).with_note("Twice: it is doubled.");
    session.set_tool_columns(vec![twice]);
    session
}

const TEN: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

fn saved(text: &str, separator: u8) -> Vec<Vec<String>> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(false)
        .from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let rows = reader.records().map(|row| row.unwrap());
    rows.map(|row| row.iter().map(Into::into).collect())
        .collect()
}

fn headings(view: &View) -> Vec<&str> {
    let columns = view.sheet.columns().iter();
    columns.map(|column| &column.heading[..]).collect()
}

fn frames(view: &View) -> Vec<usize> {
    let rows = 0..view.rows();
    rows.map(|row| view.frame(row).unwrap()).collect()
}

/// The file is what a student hands in, so the window may say nothing else.
#[test]
fn it_says_what_the_saved_table_says() {
    for names in [&["Ball"][..], &["Red", "Blue"]] {
        let session = throw(&TEN, names);
        let view = Choices::default().view(&session);
        let file = saved(&session.table_text(), b',');
        let (last, own) = file[0].split_last().unwrap();
        assert_eq!((&last[..], headings(&view).len()), ("Notes", own.len()));
        assert_eq!(headings(&view), own);
        let has = |heading: &str| own.iter().any(|h| h.contains(heading));
        assert!(has("± Twice") && has(CHECK) && has("eft out"), "{own:?}");
        assert_eq!(view.rows(), file.len() - 1);
        for (row, line) in file[1..].iter().enumerate() {
            let columns = view.sheet.columns().iter();
            let cells: Vec<String> = columns.map(|column| column.full(row)).collect();
            assert_eq!(cells, line[..own.len()], "row {row}");
        }
        let notes: Vec<_> = file[1..].iter().map(|line| &line[own.len()]).collect();
        let notes: Vec<_> = notes.into_iter().filter(|note| !note.is_empty()).collect();
        assert_eq!(view.sheet.notes().iter().collect::<Vec<_>>(), notes);
        assert!(notes.iter().any(|note| *note == "Twice: it is doubled."));
    }
}

#[test]
fn a_heading_sorts_up_then_down_then_by_time() {
    let session = throw(&TEN, &["Ball"]);
    let before = session.project().clone();
    let mut choices = Choices::default();
    choices.turn("Twice");
    assert_eq!(choices.direction("Twice"), Some(Direction::Up));
    // Nothing goes last, whichever way the rest are sorted.
    let up = frames(&choices.view(&session));
    assert_eq!(up, [0, 1, 3, 4, 5, 6, 7, 8, 9, 2]);
    choices.turn("Twice");
    let down = choices.view(&session);
    assert_eq!(frames(&down), [9, 8, 7, 6, 5, 4, 3, 1, 0, 2]);
    assert!(down.is_left_out(9) && down.is_to_check(3));
    assert_eq!(down.row_of(9), Some(0));
    choices.turn("Twice");
    assert_eq!(frames(&choices.view(&session)), TEN);
    assert_eq!(session.project(), &before);
}

#[test]
fn a_hidden_column_takes_its_uncertainty_and_its_order_along() {
    let session = throw(&TEN, &["Ball"]);
    let mut choices = Choices::default();
    let all = choices.view(&session).sheet.columns().len();
    choices.turn("Twice");
    choices.turn("Twice");
    choices.show_column("Twice", false);
    let view = choices.view(&session);
    assert_eq!(view.sheet.columns().len(), all - 2);
    assert!(!headings(&view).iter().any(|h| h.contains("Twice")));
    assert!(
        !view
            .sheet
            .notes()
            .iter()
            .any(|note| note.starts_with("Twice"))
    );
    assert_eq!(
        (frames(&view), choices.direction("Twice")),
        (TEN.to_vec(), None)
    );
    // The way to the video stays, and has no tick to take away.
    assert!(view.choices.iter().all(|choice| choice.name != "Frame"));
    let hidden = view.choices.iter().filter(|choice| !choice.is_shown);
    assert_eq!(hidden.count(), 1);
    choices.show_all();
    assert_eq!(choices.view(&session).sheet.columns().len(), all);
}

#[test]
fn the_rows_chosen_are_copied_with_every_digit() {
    let session = throw(&TEN, &["Ball"]);
    let mut choices = Choices::default();
    let view = choices.view(&session);
    let file = saved(&session.table_text(), b',');
    assert_eq!(saved(&choices.copy(&view, None), b'\t'), file);
    // One row is only where the keyboard is.
    choices.choose(4);
    assert_eq!(choices.copy(&view, None).lines().count(), 11);
    // From below to above, as well.
    choices.extend(3);
    let some = saved(&choices.copy(&view, None), b'\t');
    // Neither row is left out or to check, so there are no columns for that.
    let own = view.sheet.columns().len() - 2;
    let without_notes = |rows: &[Vec<String>]| -> Vec<Vec<String>> {
        rows.iter().map(|row| row[..own].to_vec()).collect()
    };
    assert_eq!(some.len(), 3);
    assert_eq!(without_notes(&some[1..]), without_notes(&file[4..6]));

    let commas = choices.copy(&view, Some(Decimal::Comma));
    assert!(commas.contains("0,05\t"), "{commas}");
    // Ctrl+C goes on in the same way.
    assert_eq!(choices.copy(&view, None), commas);
}

#[test]
fn a_change_shows_at_once_and_forgets_the_rows_chosen() {
    let mut session = throw(&TEN, &["Ball"]);
    let mut choices = Choices::default();
    let first = choices.view(&session);
    choices.choose_all(&first);
    assert_eq!(choices.chosen().unwrap().rows(), 0..=9);
    assert!(Rc::ptr_eq(&first, &choices.view(&session)), "it is kept");
    // A tool can have a new answer while the project stays as it is.
    let nine = (0..9).map(|_| Value::new(1.0, None));
    session.set_tool_columns(vec![Column::numbers("New", "", "", nine)]);
    let view = choices.view(&session);
    assert!(headings(&view).contains(&"New") && choices.chosen().is_none());
    session.show(4);
    session.remove_point();
    assert_eq!(choices.view(&session).rows(), 9);
}

/// The table in a window of its own, in a panel that scrolls, as it is beside the video.
fn window(session: Session, size: Vec2) -> Harness<'static, (DataTable, Session)> {
    let mut tool = DataTable::default();
    let mut session = session;
    tool.enter(&mut session);
    let harness = Harness::builder()
        .with_size(size)
        .with_step_dt(0.25)
        .with_context_setup(crate::ui::theme::apply);
    let mut harness = harness.build_ui_state(
        |ui, (tool, session): &mut (DataTable, Session)| {
            let area = ScrollArea::vertical().auto_shrink(false);
            area.show(ui, |ui| tool.panel(ui, session));
        },
        (tool, session),
    );
    harness.run_steps(4);
    harness
}

fn long(frames: usize) -> Session {
    let mut opened = opened();
    opened.clip.times = (0..frames).map(|n| n as f64 / 60.0).collect();
    opened.project.clip.frames = frames;
    let mut object = TrackedObject::new("Ball");
    for frame in 0..frames {
        let mut mark = tracked(frame, 0, 0);
        mark.pixel = place(frame % 60);
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    Session::new(opened)
}

/// Drawing has to cost the same however many rows there are.
#[test]
fn only_the_rows_in_sight_are_drawn() {
    let drawn = |frames: usize| {
        let mut window = window(long(frames), vec2(500.0, 500.0));
        window.key_press(Key::End);
        window.run_steps(4);
        assert_eq!(window.state().1.frame(), frames - 1);
        let is_row = |node: &AccessKitNode<'_>| node.role() == Role::Row;
        let rows: Vec<_> = window
            .query_all_by(is_row)
            .map(|node| node.accesskit_node().label().unwrap())
            .collect();
        assert!(
            rows.last()
                .unwrap()
                .contains(&format!("Frame: {}", frames - 1))
        );
        let first = window.state().0.widths.as_ref().unwrap().0.clone();
        let start = std::time::Instant::now();
        window.run_steps(20);
        let each = start.elapsed() / 20;
        eprintln!("{frames} rows: {each:?} for each drawing");
        let now = window.state().0.widths.as_ref().unwrap().0.clone();
        assert!(Rc::ptr_eq(&first, &now), "worked out once");
        (rows.len(), window.output().shapes.len())
    };
    let (rows, shapes) = drawn(100);
    let (more_rows, more_shapes) = drawn(10_000);
    assert!((10..40).contains(&rows), "{rows} rows");
    assert!(rows.abs_diff(more_rows) <= 1, "{rows} and {more_rows}");
    // A row at the edge can be in sight or not.
    assert!(
        shapes.abs_diff(more_shapes) * rows <= 2 * shapes,
        "{shapes} and {more_shapes}"
    );
}

#[test]
fn keys_go_from_row_to_row_and_choose_more_with_shift() {
    let mut window = window(throw(&TEN, &["Ball"]), vec2(400.0, 400.0));
    let press = |window: &mut Harness<'_, _>, held, key| {
        window.key_press_modifiers(held, key);
        window.run_steps(2);
    };
    let (none, shift) = (Modifiers::NONE, Modifiers::SHIFT);
    for (key, frame) in [
        (Key::ArrowDown, 1),
        (Key::ArrowDown, 2),
        (Key::ArrowUp, 1),
        (Key::End, 9),
        (Key::ArrowDown, 9),
        (Key::PageUp, 0),
        (Key::PageDown, 9),
        (Key::Home, 0),
    ] {
        press(&mut window, none, key);
        assert_eq!(window.state().1.frame(), frame, "{key:?}");
    }
    press(&mut window, shift, Key::ArrowDown);
    press(&mut window, shift, Key::ArrowDown);
    let (tool, session) = window.state();
    assert_eq!(tool.choices.chosen().unwrap().rows(), 0..=2);
    assert_eq!(
        session.frame(),
        0,
        "choosing more leaves the video where it is"
    );
    press(&mut window, Modifiers::COMMAND, Key::A);
    let chosen = window.state().0.choices.chosen();
    assert_eq!(chosen.unwrap().rows(), 0..=9);
}

/// Columns that do not fit are reached without a pointer.
#[test]
fn the_side_arrows_bring_every_column_into_sight() {
    let mut window = window(throw(&TEN, &["Ball"]), vec2(400.0, 400.0));
    let sees = |window: &Harness<'_, _>, name: &str| {
        let found = window.query_all_by_label(name).next();
        found.is_some_and(|node| node.rect().width() > 30.0)
    };
    assert!(sees(&window, "t / s") && !sees(&window, "Twice"));
    for _ in 0..60 {
        window.key_press(Key::ArrowRight);
        window.run_steps(2);
    }
    assert!(sees(&window, CHECK) && sees(&window, "Frame") && !sees(&window, "t / s"));
    for _ in 0..60 {
        window.key_press(Key::ArrowLeft);
        window.run_steps(2);
    }
    assert!(sees(&window, "t / s"));
}

#[test]
fn a_clip_without_points_says_what_to_do() {
    let session = throw(&[], &["Ball"]);
    assert!(DataTable::default().why_not(&session).is_some());
    let view = Choices::default().view(&session);
    assert_eq!((view.rows(), view.last(), view.row_of(0)), (0, None, None));
    window(session, vec2(300.0, 300.0));
    assert!(
        DataTable::default()
            .why_not(&throw(&TEN, &["Ball"]))
            .is_none()
    );
}

#[test]
fn rows_are_chosen_one_by_one_and_in_ranges() {
    let mut choices = Choices::default();
    let rows = |choices: &Choices| -> Vec<usize> {
        let rows: Vec<usize> = choices.rows().into_iter().collect();
        let each: Vec<usize> = (0..20).filter(|row| choices.is_chosen(*row)).collect();
        assert_eq!((&each, choices.count()), (&rows, rows.len()));
        rows
    };
    assert!(rows(&choices).is_empty());
    choices.choose(2);
    choices.extend(4);
    choices.toggle(8);
    assert_eq!(rows(&choices), [2, 3, 4, 8]);
    // A range from there on, over some that were chosen before.
    choices.extend(3);
    assert_eq!(rows(&choices), [2, 3, 4, 5, 6, 7, 8]);
    choices.toggle(5);
    assert_eq!(rows(&choices), [2, 3, 4, 6, 7, 8]);
    choices.toggle(5);
    choices.toggle(5);
    // Only going somewhere changes nothing.
    choices.go_to(12);
    choices.go_to(6);
    assert_eq!(rows(&choices), [2, 3, 4, 6, 7, 8]);
    assert_eq!(choices.chosen().unwrap().to, 6);
    choices.choose(1);
    assert_eq!(rows(&choices), [1]);
    choices.toggle(1);
    assert!(rows(&choices).is_empty());
}

/// Rows are not frames once they are sorted.
#[test]
fn the_rows_chosen_are_copied_and_changed_by_their_frames() {
    let mut session = throw(&TEN, &["Ball"]);
    let mut choices = Choices::default();
    choices.turn("Frame");
    choices.turn("Frame");
    let view = choices.view(&session);
    assert_eq!(view.frame(0), Some(9));
    choices.choose(0);
    choices.toggle(4);
    choices.toggle(9);
    let copied = saved(&choices.copy(&view, None), b'\t');
    let column: Vec<&str> = copied[1..].iter().map(|row| &row[0][..]).collect();
    assert_eq!(column, ["9", "5", "0"]);
    let frames = choices.frames(&view, 3);
    assert_eq!(frames, BTreeSet::from([0, 5, 9]));
    session.leave_out(&frames, true);
    let view = choices.view(&session);
    assert_eq!(choices.frames(&view, 3), BTreeSet::from([3]));
    choices.choose_frames(&view, &frames);
    assert_eq!(choices.frames(&view, 3), frames);
}

/// Each change is worked out once, and choosing costs little however much is chosen.
#[test]
fn ten_thousand_rows_can_be_chosen_and_changed() {
    let timed = |what: &str, act: &mut dyn FnMut()| {
        let start = std::time::Instant::now();
        act();
        let took = start.elapsed();
        eprintln!("10000 rows, {what}: {took:?}");
        // Far more than it takes, so that a busy computer does not fail this.
        assert!(took.as_secs() < 20, "{what} took {took:?}");
    };
    let mut window = window(long(10_000), vec2(500.0, 500.0));
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run_steps(2);
    timed("20 drawings with all chosen", &mut || window.run_steps(20));
    window.get_by_label("Edit").click();
    window.run_steps(4);
    window.get_by_label("Delete 10000 points…");
    timed("20 drawings with the menu", &mut || window.run_steps(20));
    window.get_by_label("Leave out 10000 points").click();
    timed("leaving out all", &mut || window.run_steps(4));
    assert_eq!(window.state().1.object().left_out.len(), 10_000);
    let every_other: BTreeSet<usize> = (0..10_000).step_by(2).collect();
    let session = &mut window.state_mut().1;
    timed("taking back half", &mut || {
        assert_eq!(session.leave_out(&every_other, false), 5_000);
    });
    timed("shifting half", &mut || {
        session.shift_points(&every_other, ["1", "1"]).unwrap();
    });
    timed("a note", &mut || session.write_note(7, "here").unwrap());
    timed("deleting half", &mut || {
        assert_eq!(session.delete_points(&every_other), 5_000);
    });
    timed("drawing it again", &mut || window.run_steps(1));
}

/// With several objects the menu and the forms say which is meant, however long its name is.
#[test]
fn a_long_name_fits_in_the_menu_and_the_forms() {
    let size = vec2(300.0, 320.0);
    let mut window = window(throw(&TEN, &["W".repeat(200).as_str(), "Ball"]), size);
    let fits = |window: &Harness<'_, _>, start: &str| {
        let starts = |node: &AccessKitNode<'_>| {
            let words = node.label().or_else(|| node.value());
            words.is_some_and(|words| words.starts_with(start))
        };
        let rects: Vec<_> = window.query_all_by(starts).map(|n| n.rect()).collect();
        assert!(!rects.is_empty(), "{start}");
        for rect in rects {
            assert!(
                rect.left() >= 0.0 && rect.right() <= size.x,
                "{start} {rect:?}"
            );
        }
    };
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run_steps(2);
    window.get_by_label("Edit").click();
    window.run_steps(4);
    for start in [
        "Move 10 points of W",
        "Leave out 9 points of W",
        "Delete 10 points of W",
    ] {
        fits(&window, start);
    }
    let is_delete = |node: &AccessKitNode<'_>| {
        node.role() == Role::Button && node.label().is_some_and(|l| l.starts_with("Delete 10"))
    };
    window.get_by(is_delete).click();
    window.run_steps(4);
    window.get_by_label("Cancel");
    fits(&window, "Delete 10 points of W");
}
