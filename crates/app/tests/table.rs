//! A person with the table beside the video.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, Role};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_core::demo;

fn open_table(person: &mut Person<'_>) {
    graph_the_sample(person);
    person.click("Table");
    assert!(!rows(person).is_empty());
}

/// The lines in sight: what they say, where they are, and which is marked.
fn rows(person: &Person<'_>) -> Vec<(String, Pos2, bool)> {
    let is_row = |node: &AccessKitNode<'_>| node.role() == Role::Row;
    let mut rows: Vec<_> = person
        .window
        .query_all_by(is_row)
        .map(|node| {
            let inner = node.accesskit_node();
            let marked = inner.is_selected() == Some(true);
            (inner.label().unwrap(), node.rect().center(), marked)
        })
        .collect();
    rows.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    rows
}

/// A number in a line, by its heading.
fn number(line: &str, heading: &str) -> f64 {
    let start = line.find(heading).expect(line) + heading.len() + 2;
    let text = line[start..].split([' ', ',']).next().unwrap();
    text.replace('−', "-").parse().expect(line)
}

/// What the steps after this put on the clipboard.
fn copied(person: &mut Person<'_>) -> Option<String> {
    (0..4).find_map(|_| {
        person.window.step();
        let commands = &person.window.output().platform_output.commands;
        commands.iter().find_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
    })
}

/// Click without letting any time pass after it.
fn press(person: &mut Person<'_>, pos: Pos2) {
    person.window.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        person.window.step();
        person.window.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
}

fn cells(text: &str) -> Vec<Vec<&str>> {
    text.lines()
        .map(|line| line.split('\t').collect())
        .collect()
}

#[test]
fn a_line_leads_to_its_frame_and_the_frame_to_its_line() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let height = person.graph_height();
        let before = person.session().project().clone();
        person.click("Table");
        assert!(person.sees("Here is your table."));
        let bar = ["Show graph", "Columns", "Copy table", "More"];
        let heights = bar.map(|name| person.find(name).y);
        assert!(heights.iter().all(|y| *y == heights[0]), "{heights:?}");
        // The pixels of a real screen are not exactly as wide as these.
        let spare = size.x - 5.0 - person.window.get_by_label("More").rect().right();
        assert!(spare >= 3.0, "{spare} left at {size}");
        person.find("More detail");
        let shown = rows(&person);
        assert!(shown.len() >= 5, "{} lines at {size}", shown.len());
        let (line, at, _) = &shown[2];
        person.click_at(*at);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        let frame = person.session().frame();
        let time = person.session().clock(frame);
        assert!(line.starts_with(&format!("t / s: {}", &time[..time.len() - 2])));
        let marked = rows(&person).into_iter().find(|row| row.2);
        assert_eq!(&marked.expect("one is marked").0, line);

        person.press(Key::ArrowDown);
        assert_eq!(person.session().frame(), frame + 1);
        person.press(Key::End);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        assert_eq!(person.session().frame(), demo::FRAMES - 1);
        assert!(rows(&person).last().unwrap().2, "it is scrolled to");
        person.click("Show graph");
        assert_eq!(person.graph_height(), height);
        assert_eq!(person.session().project(), &before);
    }
}

#[test]
fn a_heading_sorts_the_lines_and_nothing_else() {
    let mut person = Person::at(LAPTOP);
    open_table(&mut person);
    let before = person.session().project().clone();
    let heights = |person: &Person<'_>| {
        let lines = rows(person).into_iter();
        lines
            .map(|row| number(&row.0, "y / m"))
            .collect::<Vec<f64>>()
    };
    person.click("y / m");
    assert!(heights(&person).is_sorted());
    // From far down, where the ball is highest, sorting leads to the first line.
    person.tab_to("Table of ");
    person.press(Key::End);
    person.click("t / s");
    let first = &rows(&person)[0].0;
    let start = person.session().clock(0).replace(" s", ",");
    assert!(first.starts_with(&format!("t / s: {start}")), "{first}");
    person.click("y / m");
    person.click("y / m, smallest first");
    assert!(heights(&person).is_sorted_by(|a, b| a >= b));
    person.click("y / m, largest first");
    person.find("t / s, smallest first");
    person.find("y / m");
    assert_eq!(person.session().project(), &before);
}

/// At 200 % the window has it under the video.
#[test]
fn what_no_uncertainty_covers_stays_in_sight() {
    let count = |person: &Person<'_>, text: &str| {
        let found = person.window.query_all_by_label_contains(text);
        found.map(|node| node.rect()).collect::<Vec<_>>()
    };
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_table(&mut person);
        for more in [false, true] {
            if more {
                person.click("More detail");
            }
            let told = count(&person, "The uncertainty does not cover ");
            assert_eq!(told.len(), 1, "at {size}, more: {more}");
            assert!(person.window.ctx.content_rect().contains_rect(told[0]));
        }
        assert_eq!(count(&person, "± gives a 95 % interval.").len(), 1);
    }
}

#[test]
fn the_table_or_a_part_of_it_is_copied() {
    let mut person = Person::at(LAPTOP);
    open_table(&mut person);
    let button = person.find("Copy table");
    press(&mut person, button);
    let text = copied(&mut person).expect("the table");
    let table = cells(&text);
    assert_eq!(table.len(), demo::FRAMES + 1);
    let has = |name: &str| table[0].contains(&name);
    assert!(has("t / s") && has("y / m") && has("± y / m (95 %)"));
    person.look();

    // Drag over three lines, then copy with the keys.
    let shown = rows(&person);
    person.drag(shown[1].1, shown[3].1);
    person.find("Copy cells");
    person.window.event(Event::Copy);
    let text = copied(&mut person).expect("the cells");
    assert_eq!(cells(&text).len(), 1 + 3);

    // Up to here, with Shift.
    person.click_at(shown[0].1);
    let hold = |person: &Person<'_>, keys| person.window.event(Event::ModifiersChanged(keys));
    // The first line may have been half hidden, and has moved into sight.
    let shown = rows(&person);
    let from = shown.iter().position(|row| row.2).unwrap();
    hold(&person, Modifiers::SHIFT);
    person.click_at(shown[from + 4].1);
    hold(&person, Modifiers::NONE);
    person.look();
    person.window.event(Event::Copy);
    let text = copied(&mut person).expect("the cells");
    assert_eq!(cells(&text).len(), 1 + 5);

    person.press(Key::Escape);
    person.find("Copy table");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.find("Copy cells");
}

#[test]
fn a_gap_has_a_line_and_can_be_gone_to() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press(Key::Home);
    for _ in 0..5 {
        person.press(Key::ArrowRight);
    }
    person.press(Key::Delete);
    person.press(Key::Home);
    person.click("Table");
    let lines = rows(&person);
    assert_eq!(lines[5].0, "1 frame has no point");
    person.click("Go to the next gap");
    assert_eq!(person.session().frame(), 5);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    assert!(rows(&person)[5].2, "it is marked");
    // Told once, also with everything else.
    for _ in 0..2 {
        let told = "has no position";
        let count = person.window.query_all_by_label_contains(told).count();
        assert_eq!(count, 1);
        person.click("More detail");
    }

    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(rows(&person).iter().all(|row| row.0.contains("y / m")));
}

#[test]
fn columns_are_chosen_from_a_list_that_stays_open() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_table(&mut person);
        person.click("Columns");
        // The tape has that name as well.
        let tick = person.window.get_by_role_and_label(Role::CheckBox, "Frame");
        let at = tick.rect().center();
        person.click_at(at);
        person.click("Position along x (x / m)");
        person.press(Key::Escape);
        let line = &rows(&person)[0].0;
        assert!(
            line.contains("Frame: ") && !line.contains("x / m"),
            "{line}"
        );
    }
}

#[test]
fn a_curve_adds_how_far_each_point_is_from_it() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        person.click("Table");
        let heading = "Distance in y from the parabola / m";
        let has = |line: &str| line.contains(&format!("{heading}: "));
        assert!(rows(&person).iter().all(|row| has(&row.0)), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(rows(&person).iter().all(|row| !has(&row.0)), "at {size}");
    }
}

/// No mouse at all.
#[test]
fn the_table_can_be_used_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press(Key::Home);
    person.tab_to("Table");
    person.press(Key::Enter);
    person.tab_to("Table of ");
    person.press(Key::ArrowDown);
    assert_eq!(person.session().frame(), 1);
    person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    person.press_with(Modifiers::SHIFT, Key::ArrowRight);
    // Selecting more leaves the video where it is.
    assert_eq!(person.session().frame(), 1);
    person.window.event(Event::Copy);
    let text = copied(&mut person).expect("the cells");
    let table = cells(&text);
    assert_eq!(table.len(), 1 + 2);
    assert_eq!(table[0][..2], ["t / s", "x / m"]);
}
