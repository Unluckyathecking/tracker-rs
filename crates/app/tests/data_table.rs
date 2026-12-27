//! A person with the data table beside the video.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, OutputCommand, Pos2, Rect, Role, Shape};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_core::demo;
use tracker_core::geom::Point;

const SIZES: [eframe::egui::Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

/// Find it by another word than its name.
fn open_table(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("numbers");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("table"));
}

/// The rows in sight: what they say, where they are, and which is marked.
fn rows(person: &Person<'_>) -> Vec<(String, Rect, bool)> {
    let is_row = |node: &AccessKitNode<'_>| node.role() == Role::Row;
    let rows = person.window.query_all_by(is_row).map(|node| {
        let inner = node.accesskit_node();
        let marked = inner.is_selected() == Some(true);
        (inner.label().unwrap(), node.rect(), marked)
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    rows
}

/// A number in a row, by its heading.
fn number(row: &str, heading: &str) -> f64 {
    let start = row.find(&format!("{heading}: ")).expect(row) + heading.len() + 2;
    let text = row[start..].split([' ', ',']).next().unwrap();
    text.replace('−', "-").parse().expect(row)
}

fn starts<'a>(name: &'a str) -> impl Fn(&AccessKitNode<'_>) -> bool + 'a {
    move |node| node.label().is_some_and(|label| label.starts_with(name))
}

fn table(person: &Person<'_>) -> Rect {
    person.window.get_by(starts("Data table of")).rect()
}

fn video(person: &Person<'_>) -> [Pos2; 2] {
    let (width, height) = (person.session().clip.width, person.session().clip.height);
    let corner = Point::new(width as f64, height as f64);
    [Point::new(0.0, 0.0), corner].map(|at| person.on_screen(at))
}

/// What the steps after this put on the clipboard.
fn copied(person: &mut Person<'_>, act: impl FnOnce(&mut Person<'_>)) -> String {
    act(person);
    let found = (0..4).find_map(|_| {
        person.window.step();
        let commands = &person.window.output().platform_output.commands;
        commands.iter().find_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
    });
    found.expect("something was copied")
}

#[test]
fn a_row_leads_to_its_frame_and_closing_gives_the_room_back() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        // The video's place depends on the frame, so compare at one frame.
        person.press(Key::End);
        person.click("Back one frame");
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        let before = (person.graph_height(), video(&person));
        let project = person.session().project().clone();
        open_table(&mut person);
        let shown = rows(&person);
        assert!(shown.len() >= 3, "{} rows at {size}", shown.len());
        let (row, at, _) = &shown[2];
        person.click_at(at.center());
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        assert_eq!(person.session().frame(), number(row, "Frame") as usize);
        let marked: Vec<_> = rows(&person).into_iter().filter(|row| row.2).collect();
        assert_eq!((marked.len(), &marked[0].0), (1, row));

        person.press(Key::End);
        assert_eq!(person.session().frame(), demo::FRAMES - 1);
        assert!(rows(&person).last().unwrap().2, "it is scrolled to");
        // The video can lead too.
        person.click("Back one frame");
        let marked = rows(&person).into_iter().find(|row| row.2);
        let marked = marked.expect("one is marked");
        assert_eq!(number(&marked.0, "Frame") as usize, demo::FRAMES - 2);
        person.wait("its picture", |p| p.window.state().is_up_to_date());

        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert!(rows(&person).is_empty());
        assert_eq!((person.graph_height(), video(&person)), before, "at {size}");
        assert_eq!(person.session().project(), &project);
    }
}

/// Nothing is cut off, and the panel round it has nothing to scroll.
#[test]
fn it_fits_beside_the_video() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open_table(&mut person);
        for notes in [false, true] {
            let buttons = ["Columns", "Copy all", "Notes"].map(|name| person.find(name).y);
            assert!(buttons.iter().all(|y| *y == buttons[0]), "at {size}");
            let play = person.window.get_by_label("Play").rect();
            let table = table(&person);
            assert!(table.bottom() <= play.top(), "{table:?} at {size}");
            let few = if notes { 1 } else { 3 };
            let count = rows(&person).len();
            assert!(count >= few, "{count} rows, notes: {notes}, at {size}");
            let [from, to] = video(&person);
            assert!(to.x - from.x > 0.25 * size.x, "the video at {size}");
            person.click("Notes");
        }
    }
}

/// With or without the notes, and at every size.
#[test]
fn what_no_uncertainty_covers_stays_in_sight() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let told = person.session().analysis().not_covered.clone();
        assert!(!told.is_empty());
        open_table(&mut person);
        for _ in 0..2 {
            let first = told.split('.').next().unwrap();
            assert!(person.sees(first), "{first} at {size}");
            // In a short window the notes are closed at first, and nothing cuts this off.
            let is_closed = !person.sees("Numbers are rounded here");
            if is_closed {
                let mut shapes = person.window.output().shapes.iter();
                let is_whole = shapes.any(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text().contains(first) => {
                        let bottom = text.pos.y + text.galley.rect.bottom();
                        bottom <= clipped.clip_rect.bottom() + 1.0
                    }
                    _ => false,
                });
                assert!(is_whole, "{first} is cut off at {size}");
            }
            person.click("Notes");
        }
    }
}

/// It stands in the graph's place, so what the graph warns of is said here.
#[test]
fn what_the_graph_warns_of_stays_in_sight() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        // Deleting a point in the middle leaves a gap, which is worth a warning.
        person.press(Key::Home);
        for _ in 0..5 {
            person.press(Key::ArrowRight);
        }
        person.press(Key::Delete);
        let told = person.session().warnings();
        let first = told.first().expect("a warning").clone();
        open_table(&mut person);
        for _ in 0..2 {
            assert!(person.sees(&first), "{first} at {size}");
            person.click("Notes");
        }
    }
}

#[test]
fn a_heading_sorts_the_rows() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_table(&mut person);
    let across = |person: &Person<'_>| -> Vec<f64> {
        let rows = rows(person).into_iter();
        rows.map(|row| number(&row.0, "t / s")).collect()
    };
    person.click("t / s");
    assert!(across(&person).is_sorted());
    person.click("t / s, smallest first");
    assert!(across(&person).is_sorted_by(|a, b| a >= b));
    let frame = number(&rows(&person)[0].0, "Frame") as usize;
    assert_eq!(frame, demo::FRAMES - 1);
    // A row still leads to its own frame.
    let at = rows(&person)[0].1.center();
    person.click_at(at);
    assert_eq!(person.session().frame(), frame);
    person.click("t / s, largest first");
    person.find("t / s");
}

#[test]
fn columns_are_ticked_in_a_list_that_stays_open() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open_table(&mut person);
        person.click("Columns");
        let tick = person
            .window
            .get_by_role_and_label(Role::CheckBox, "Video time / s");
        let tick = tick.rect().center();
        person.click_at(tick);
        person.press(Key::Escape);
        // Escape was for the list.
        assert_eq!(person.session().in_hand(), Some("table"));
        let row = &rows(&person)[0].0;
        assert!(
            !row.contains("Video time") && row.contains("t / s"),
            "{row}"
        );
        assert!(person.session().table_text().contains("Video time / s"));
    }
}

#[test]
fn rows_are_copied_from_a_menu_or_with_the_keys() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_table(&mut person);
    person.click("Copy all");
    let at = person.find("With commas, as in 9,81");
    let text = copied(&mut person, |person| {
        for pressed in [true, false] {
            person.window.event(Event::PointerMoved(at));
            person.window.event(Event::PointerButton {
                pos: at,
                button: eframe::egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
    });
    assert_eq!(text.lines().count(), demo::FRAMES + 1);
    person.look();
    let shown = rows(&person);
    person.drag(shown[1].1.center(), shown[3].1.center());
    person.find("Copy 3 rows");
    let text = copied(&mut person, |person| person.window.event(Event::Copy));
    assert_eq!(text.lines().count(), 1 + 3);
}

/// No mouse at all.
#[test]
fn the_table_can_be_used_with_the_keyboard() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("data table");
        person.press(Key::Enter);
        // The keys are for the table at once.
        person.press(Key::ArrowDown);
        assert_eq!(person.session().frame(), 1);
        let name = person.window.get_by(starts("Data table of"));
        let name = name.accesskit_node().label().unwrap();
        assert!(name.contains("Frame: 1, "), "{name}");
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        person.find("Copy 2 rows");
        person.tab_to("Columns");
        person.tab_to("Data table of");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        person.graph_height();
    }
}

#[test]
fn two_objects_stand_in_one_table() {
    let folder = tempfile::tempdir().unwrap();
    let places = |t: f64| {
        [
            Point::new(120.0 + 330.0 * t, 200.0),
            Point::new(500.0 - 210.0 * t, 330.0),
        ]
    };
    let clip = balls::two_balls(folder.path(), 20, places);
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
    open_table(&mut person);
    let row = &rows(&person)[0].0;
    let (first, second) = ("x (Object A) / m: ", "x (Object B) / m: ");
    assert!(row.contains(first) && row.contains(second), "{row}");
}

#[test]
fn undoing_every_point_says_why_there_is_no_table() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_table(&mut person);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(person.session().object().marks.is_empty());
    assert!(person.sees("There are no points yet."));
    person.press_with(Modifiers::COMMAND, Key::Y);
    assert!(!rows(&person).is_empty());
}
