//! A person who plots numbers of their own, and fits a curve to them.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Rect, Role, Shape, TouchPhase, Vec2,
    pos2, vec2,
};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST, tell};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tracker_app::model::Request;
use tracker_core::notation::{self, Decimal, Notation, Style, Time, Units};
use tracker_core::project::{Project, UNITS};

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const NUMBERS: &str = "Your numbers";
const CURVE: &str = "Curve through your data";
const EQUATION: &str = "Equation for your data";

/// The period of a pendulum against its length, as copied from a spreadsheet.
const PENDULUM: &str = "Length (m)\tPeriod (s)\t± (s)\r\n\
    0.20\t0.91\t0.03\r\n0.40\t1.26\t0.03\r\n0.60\t1.56\t0.03\r\n0.80\t1.78\t0.03\r\n\
    1.00\t2.02\t0.03\r\n";

/// Find it by another word than its name.
fn open_tool(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("csv");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("own_data"));
}

fn paste(person: &mut Person<'_>, text: &str) {
    person.did.push(format!("paste {} bytes", text.len()));
    person.window.event(Event::Paste(text.into()));
    person.look();
}

/// The graph's name for a screen reader, and where it is.
fn graph(person: &Person<'_>) -> Option<(String, Rect)> {
    let is_graph = |node: &AccessKitNode<'_>| {
        node.role() == Role::Canvas
            && node
                .label()
                .is_some_and(|name| name.starts_with("Your data: "))
    };
    let graph = person.window.query_by(is_graph)?;
    Some((graph.accesskit_node().label().unwrap(), graph.rect()))
}

/// The name of a line on the graph is painted and is no label.
fn is_painted(person: &Person<'_>, text: &str) -> bool {
    let mut shapes = person.window.output().shapes.iter();
    shapes.any(|clipped| match &clipped.shape {
        Shape::Text(shape) => shape.galley.text() == text,
        _ => false,
    })
}

fn has_focus(person: &Person<'_>, name: &str) -> bool {
    let here =
        |node: &AccessKitNode<'_>| node.is_focused() && node.label().as_deref() == Some(name);
    person.window.query_by(here).is_some()
}

fn wait_for_the_curve(person: &mut Person<'_>) {
    person.wait("the curve", |p| !p.session().is_working("own_data"));
}

fn saved(person: &Person<'_>) -> String {
    let part = person.session().project().tools.get("own_data");
    part.map(|part| part.to_string()).unwrap_or_default()
}

fn folder(name: &str) -> PathBuf {
    let name = format!("tracker-own-data-{name}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Turn the wheel over the right of the window, where the panel is.
fn scroll(person: &mut Person<'_>, by: f32) {
    let size = person.window.ctx.content_rect().size();
    person
        .window
        .event(Event::PointerMoved(pos2(size.x - 60.0, 0.6 * size.y)));
    person.window.event(Event::MouseWheel {
        source: MouseWheelSource::Wheel,
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -by),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    person.window.run_steps(12);
}

#[test]
fn numbers_from_a_spreadsheet_become_a_graph_and_a_curve_with_the_mouse() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        open_tool(&mut person);
        assert!(has_focus(&person, NUMBERS), "at {size}");
        paste(&mut person, PENDULUM);
        let (name, rect) = graph(&person).expect("a graph");
        assert_eq!(name, "Your data: Period (s) against Length (m), 5 points");
        assert!(rect.height() >= 60.0, "{rect:?} at {size}");
        assert!(person.window.ctx.content_rect().contains_rect(rect));
        person.tab_to(CURVE);
        person.press(Key::Enter);
        person.press(Key::Tab);
        person.press(Key::Tab);
        person.press(Key::Enter);
        wait_for_the_curve(&mut person);
        assert!(
            saved(&person).contains("\"Ready\":\"Line\""),
            "{}",
            saved(&person)
        );
        // What is below can be scrolled to, and the graph does not grow meanwhile.
        let rect = graph(&person).expect("a graph").1;
        scroll(&mut person, 30.0);
        let scrolled = graph(&person).expect("a graph").1;
        let grown = scrolled.height() - rect.height();
        assert!(grown.abs() < 1.0, "{rect:?} {scrolled:?} at {size}");
        scroll(&mut person, 1000.0);
        let last = |node: &AccessKitNode<'_>| {
            node.role() == Role::Label
                && node
                    .value()
                    .is_some_and(|text| text.contains("a ruler that is too long"))
        };
        let last = person.window.get_by(last).rect();
        assert!(last.bottom() <= size.y, "{last:?} at {size}");
        if size == LAPTOP {
            assert!(person.sees("Gradient\u{a0}b\u{a0}="));
            assert!(person.sees("s\u{a0}m⁻¹"));
            assert!(person.sees("rests on your ± and on how far"));
            person.click("± of the side");
            person.click("None");
            wait_for_the_curve(&mut person);
            assert!(person.sees("rests on the scatter alone"));
        }
    }
}

#[test]
fn it_all_works_with_the_keyboard_alone() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.tab_to("Tools");
        person.press(Key::Enter);
        person.type_text("own data");
        person.press(Key::Enter);
        assert!(has_focus(&person, NUMBERS));
        for row in [
            "L (m);T (s)",
            "0,2;0,91",
            "0,4;1,26",
            "0,6;1,56",
            "0,8;1,78",
        ] {
            person.type_text(row);
            person.press(Key::Enter);
        }
        assert!(person.sees("Found: comma") || size == SMALLEST || graph(&person).is_some());
        person.tab_to("Column for the bottom");
        person.tab_to(CURVE);
        person.press(Key::Enter);
        for _ in 0..7 {
            person.press(Key::Tab);
        }
        person.press(Key::Enter);
        assert!(
            saved(&person).contains("\"Typed\":\"\""),
            "{}",
            saved(&person)
        );
        person.tab_to(EQUATION);
        person.find(EQUATION);
        person.type_text("a*sqrt(x)");
        person.press(Key::Enter);
        wait_for_the_curve(&mut person);
        assert!(person.sees("a\u{a0}=\u{a0}2.0"), "at {size}");
        // One step for the equation, one for the choice and one for all that was typed.
        person.press(Key::Tab);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(saved(&person).contains("\"Typed\":\"\""));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(saved(&person).contains("\"curve\":null"));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(saved(&person), "");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
    }
}

#[test]
fn a_file_is_opened_saved_with_the_project_and_undone() {
    let folder = folder("file");
    let csv = folder.join("pendulum.csv");
    std::fs::write(
        &csv,
        "Length (m);Period (s)\n0,2;0,91\n0,4;\n0,6;1,56\n0,8;1,8\n",
    )
    .unwrap();
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    open_tool(&mut person);
    person.click("Open a .csv file…");
    let desk = &mut person.window.state_mut().desk;
    let asked = desk.take_requests();
    assert!(matches!(asked[..], [Request::AskForTable("own_data")]));
    assert!(!asked[0].is_to_save());
    let question = tracker_app::native::Question::new(asked[0], desk);
    person.answer(question, &csv);
    person.wait("the file", |p| graph(p).is_some());
    assert!(graph(&person).unwrap().0.ends_with("3 points"));
    assert!(person.sees("Row 3, Period: the cell is empty."));

    let file = folder.join("a.motion");
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
    let newer = std::fs::read_to_string(&file).unwrap();
    assert!(newer.contains("own_data"));

    // A file that is no table changes nothing.
    std::fs::write(&csv, [0x50, 0x4b, 3, 4, 0, 0, 0, 0]).unwrap();
    person.click("Open a .csv file…");
    let question = person.question();
    person.answer(question, &csv);
    person.wait("the file", |p| p.sees("Nothing was taken."));
    assert_eq!(person.session().project(), &project);
    // Nor does one that is not there.
    person.click("Open a .csv file…");
    let question = person.question();
    person.answer(question, &folder.join("gone.csv"));
    person.wait("the file", |p| p.sees("gone.csv could not be read"));

    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(saved(&person), "");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_long_paste_goes_only_where_it_belongs() {
    let rows: String = (0..2000).map(|k| format!("{k}\t{}\n", k % 7)).collect();
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    open_tool(&mut person);
    paste(&mut person, &rows);
    assert!(graph(&person).unwrap().0.ends_with("2000 points"));
    // The box has gone, so a second table takes the place of the first one.
    paste(&mut person, PENDULUM);
    assert!(graph(&person).unwrap().0.ends_with("5 points"));
    person.click(CURVE);
    person.click("Your equation");
    person.click(EQUATION);
    paste(&mut person, &rows);
    assert!(graph(&person).unwrap().0.ends_with("5 points"));
    paste(&mut person, "a*x + b");
    person.press(Key::Enter);
    assert!(saved(&person).contains("a*x + b"));
    wait_for_the_curve(&mut person);
    let before = saved(&person);
    paste(&mut person, &"1\t2\n".repeat(300_000));
    assert!(person.sees("Nothing was taken."));
    assert_eq!(saved(&person), before);
    // In the box with the numbers a row is added to the others.
    person.click("Edit numbers");
    paste(&mut person, "1.2\t2.2\t0.03");
    let numbers = saved(&person);
    assert!(graph(&person).unwrap().0.ends_with("6 points"), "{numbers}");
}

#[test]
fn numbers_lie_over_the_motion_with_a_time_shift() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open_tool(&mut person);
        paste(
            &mut person,
            "Time (s)\tHeight (m)\n0\t0\n0.2\t0.5\n0.4\t0.7\n0.6\t0.5",
        );
        person.tab_to("Show over the graph of");
        person.press(Key::Space);
        person.tab_to("Time shift of your data");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0,25");
        person.press(Key::Enter);
        assert!(
            saved(&person).contains("\"shift\":0.25"),
            "{}",
            saved(&person)
        );
        person.tab_to("Time shift of your data");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("soon");
        person.press(Key::Enter);
        assert!(person.sees("has to be a number of seconds"), "at {size}");
        assert!(saved(&person).contains("\"shift\":0.25"));
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert!(is_painted(&person, "Your data"), "at {size}");
    }
}

#[test]
fn ten_thousand_rows_do_not_hold_up_the_window() {
    let rows = (0..10_000).map(|k| {
        let x = f64::from(k) * 0.01;
        format!("{x:.2}\t{:.4}\t0.1", 3.0 * x + (7.0 * x).sin())
    });
    let rows = rows.collect::<Vec<_>>().join("\n");
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    open_tool(&mut person);
    let start = Instant::now();
    paste(&mut person, &rows);
    tell(&format!(
        "TIME own data, paste of 10000 rows: {:?}",
        start.elapsed()
    ));
    person.click(CURVE);
    person.click("Straight line");
    wait_for_the_curve(&mut person);
    const FRAMES: u32 = 20;
    let start = Instant::now();
    person.window.run_steps(FRAMES as usize);
    let each = start.elapsed() / FRAMES;
    tell(&format!("TIME own data, a frame with 10000 rows: {each:?}"));
    assert!(each < Duration::from_millis(250), "{each:?}");
}

/// The style belongs to the whole program, so to the next test on this thread too.
struct AsUsual;

impl Drop for AsUsual {
    fn drop(&mut self) {
        notation::set(Notation::default());
    }
}

#[test]
fn other_units_for_the_video_leave_these_numbers_in_their_own() {
    let _usual = AsUsual;
    for size in SIZES {
        notation::set_style(Style::with(Decimal::Comma));
        let mut person = Person::at(size);
        open_sample(&mut person);
        let units = Units {
            time: Time::Milliseconds,
            ..Units::default()
        };
        let desk = &mut person.window.state_mut().desk;
        let session = desk.session_mut().unwrap();
        session.set_part(UNITS, "units", &units).unwrap();
        open_tool(&mut person);
        // The point in the text is still found by itself.
        paste(&mut person, PENDULUM);
        let (name, _) = graph(&person).expect("a graph");
        assert_eq!(name, "Your data: Period (s) against Length (m), 5 points");
        assert!(is_painted(&person, "1,5") || is_painted(&person, "0,5"));
        assert!(!is_painted(&person, "1.5") && !is_painted(&person, "0.5"));
        person.tab_to(CURVE);
        person.press(Key::Enter);
        person.press(Key::Tab);
        person.press(Key::Tab);
        person.press(Key::Enter);
        wait_for_the_curve(&mut person);
        assert!(person.sees("s\u{a0}m⁻¹"), "at {size}");
        assert!(!person.sees("ms\u{a0}m⁻¹"), "at {size}");
    }
}
