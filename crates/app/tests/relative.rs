//! A person who looks at one object from another, or takes out a camera that shook.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};
use tracker_app::model::{Aim, Session};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::table::Column;

const FRAMES: usize = 40;
const RATE: f64 = 60.0;
const PER_METRE: f64 = 300.0;
const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const LINE: [Point; 2] = [Point::new(100.0, 440.0), Point::new(400.0, 440.0)];

/// A ball thrown up from a trolley, which carries it along.
fn places(t: f64) -> [Point; 2] {
    let trolley = Point::new(120.0 + 330.0 * t, 380.0);
    let up = PER_METRE * (0.15 + 2.6 * t - 4.905 * t * t);
    [trolley - Point::new(0.0, up), trolley]
}

/// How far the camera shook, in pixels.
fn shake(t: f64) -> Point {
    Point::new(9.0 * (41.0 * t).sin(), 7.0 * (33.0 * t + 1.0).sin())
}

fn name(session: &Session, place: usize) -> &str {
    &session.objects()[place].name
}

fn column(session: &Session, name: &str) -> Column {
    let mut columns = session.tool_columns().iter();
    columns.find(|column| column.name == name).unwrap().clone()
}

/// A clip, and a project with both followed.
fn made(change: impl FnOnce(&mut Project)) -> (TempDir, PathBuf) {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut project = Project::new(Clip {
        name: clip.file_name().unwrap().to_str().unwrap().into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: RATE,
    });
    let [a, b] = LINE;
    project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
    project.objects = ["Ball", "Trolley"].map(TrackedObject::new).into();
    for frame in 0..FRAMES {
        let time = frame as f64 / RATE;
        for (object, at) in project.objects.iter_mut().zip(places(time)) {
            let mark = Mark {
                cov: Cov2::round(0.02),
                run: Some(1),
                ..Mark::by_hand(time, at, 14.0)
            };
            object.marks.insert(frame, mark);
        }
    }
    change(&mut project);
    let file = folder.path().join("trolley.motion");
    project.save(&file).unwrap();
    (folder, file)
}

fn open(size: Vec2, file: &Path) -> Person<'static> {
    let mut person = Person::at(size);
    person.drop_file(file);
    person.wait("the project to open", |p| p.shows_video());
    if person.session().chosen_object().place != 0 {
        person.click("Ball");
    }
    person.press(Key::Home);
    person
}

/// Find it by another word than its name.
fn take_it(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("shake");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("relative"));
}

fn measure_from(person: &mut Person<'_>, what: &str) {
    person.click("Object to measure from");
    person.click(what);
}

/// As thrown, whatever the trolley does.
fn assert_is_the_throw(session: &Session) {
    let across = column(session, "Relative velocity along x");
    let up = column(session, "Relative velocity along y");
    let down = column(session, "Relative acceleration along y");
    for (k, row) in session.analysis().rows.iter().enumerate() {
        let held = |column: &Column, truth: f64| {
            let value = column.value(k).unwrap();
            let off = (value.value() - truth).abs();
            assert!(off <= 1.5 * value.half().unwrap(), "{off} in row {k}");
        };
        held(&across, 0.0);
        held(&up, 2.6 - 9.81 * row.state.time);
        held(&down, -9.81);
    }
}

#[test]
fn the_motion_from_a_trolley_is_read_undone_and_left() {
    let (_folder, file) = made(|_| ());
    for size in SIZES {
        let mut person = open(size, &file);
        take_it(&mut person);
        assert!(
            person.sees("Choose the object to measure from"),
            "at {size}"
        );
        assert!(person.sees("Did the camera shake"), "at {size}");
        assert!(person.sees("a camera that turned"), "at {size}");
        assert!(person.session().tool_columns().is_empty());

        measure_from(&mut person, "from Trolley");
        assert_eq!(person.session().tool_columns().len(), 6);
        assert_is_the_throw(person.session());
        for text in [
            "At 0.00 s",
            "Position x: ",
            "Position y: ",
            "Velocity x: ",
            "Velocity y: ",
            "Acceleration x: ",
            "Acceleration y: ",
            "Where the axes start makes no difference",
        ] {
            assert!(person.sees(text), "{text} at {size}");
        }

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().tool_columns().is_empty());
        assert!(!person.session().object().marks.is_empty());
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().tool_columns().len(), 6);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(person.session().tool_columns().len(), 6);

        // And it can be switched off again.
        take_it(&mut person);
        measure_from(&mut person, "from nothing (off)");
        assert!(person.session().tool_columns().is_empty(), "at {size}");
        assert!(person.session().project().tools.is_empty(), "at {size}");
    }
}

/// The numbers are in sight without scrolling, in every window.
#[test]
fn the_numbers_are_in_sight_in_every_window() {
    let (_folder, file) = made(|_| ());
    for size in SIZES {
        let mut person = open(size, &file);
        take_it(&mut person);
        measure_from(&mut person, "from Trolley");
        let play = person.window.get_by_label("Play").rect();
        let all = person.window.ctx.content_rect();
        for text in ["Position x: ", "Velocity y: "] {
            let line = person.window.get_by_label_contains(text).rect();
            assert!(all.contains_rect(line), "{text} {line:?} at {size}");
            let is_clear = line.bottom() <= play.top() || line.left() >= play.right();
            assert!(is_clear, "{line:?} under {play:?} at {size}");
        }
    }
}

/// No mouse at all.
#[test]
fn it_can_be_used_with_the_keyboard() {
    let (_folder, file) = made(|_| ());
    for size in SIZES {
        let mut person = open(size, &file);
        take_it(&mut person);
        person.tab_to("Object to measure from");
        person.press(Key::Space);
        person.tab_to("from Trolley");
        person.press(Key::Space);
        assert_eq!(person.session().tool_columns().len(), 6, "at {size}");
        // The menu may still be open, and takes this one.
        while person.window.query_by_label("from nothing (off)").is_some() {
            person.press(Key::Escape);
        }
        assert_eq!(person.session().in_hand(), Some("relative"));
        person.tab_to("Draw relative ay");
        person.press(Key::Space);
        person
            .window
            .get_by_label("Small graph of relative ay against time");
        person.tab_to("Trolley stands still");
        person.press(Key::Space);
        assert!(person.sees("This takes out shifts of the picture"));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(!person.sees("This takes out shifts of the picture"));
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
    }
}

#[test]
fn it_can_be_looked_at_the_other_way_round() {
    let (_folder, file) = made(|_| ());
    let mut person = open(LAPTOP, &file);
    take_it(&mut person);
    measure_from(&mut person, "from Trolley");
    let up = |person: &Person<'_>| {
        let column = column(person.session(), "Relative position along y");
        column.value(0).unwrap().value()
    };
    let before = up(&person);
    assert!((before - 0.15).abs() < 1e-3, "{before}");
    person.click("Swap the two");
    assert_eq!(person.session().in_hand(), Some("relative"));
    assert_eq!(person.session().chosen_object().name, "Trolley");
    assert!((up(&person) + before).abs() < 1e-9);
    // Undoing that leaves the trolley chosen, which cannot be seen from itself.
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(person.sees("choose another object to look at"));
    assert!(person.session().tool_columns().is_empty());
    person.click("Look at Ball");
    assert!((up(&person) - before).abs() < 1e-9);
}

#[test]
fn a_frame_that_misses_one_says_so() {
    let (_folder, file) = made(|project| {
        project.objects[1].marks.remove(&5);
        project.objects[0].marks.remove(&7);
    });
    for size in SIZES {
        let mut person = open(size, &file);
        take_it(&mut person);
        measure_from(&mut person, "from Trolley");
        for (frame, text) in [
            (4, "Position x: "),
            (5, "Trolley has no point in this frame"),
            (6, "Position x: "),
            (7, "Ball has no point in this frame"),
        ] {
            while person.session().frame() < frame {
                person.press(Key::ArrowRight);
            }
            assert!(person.sees(text), "{text} at {size}");
            assert_eq!(person.sees("Position x: "), text.starts_with("Position"));
        }
        assert!(person.sees("1 point has no value, because Trolley has no usable point there"));
    }
}

#[test]
fn a_click_on_the_small_graph_goes_to_that_frame() {
    let (_folder, file) = made(|_| ());
    let mut person = open(LAPTOP, &file);
    take_it(&mut person);
    measure_from(&mut person, "from Trolley");
    person.click("Draw relative y");
    let graph = "Small graph of relative y against time";
    let middle = person.window.get_by_label(graph).rect().center();
    person.click_at(middle);
    let frame = person.session().frame();
    assert!((FRAMES / 4..FRAMES * 3 / 4).contains(&frame), "{frame}");
}

#[test]
fn it_is_saved_with_the_project_and_put_in_the_table() {
    let (folder, file) = made(|_| ());
    let mut person = open(LAPTOP, &file);
    take_it(&mut person);
    measure_from(&mut person, "from Trolley");
    let project = person.session().project().clone();
    let (saved, table) = (
        folder.path().join("again.motion"),
        folder.path().join("again.csv"),
    );
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(saved.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());
    let text = std::fs::read_to_string(&table).unwrap();
    let head = text.lines().next().unwrap();
    for name in [
        "x rel (Ball) / m",
        "± vy rel (Ball) / m s⁻¹",
        "ay rel (Ball)",
    ] {
        assert!(head.contains(name), "{name}: {head}");
    }
    assert!(text.contains("Relative motion: measured from Trolley, as seen from it."));
    assert_eq!(Project::open(&saved).unwrap(), project);

    let mut person = open(LAPTOP, &saved);
    assert_is_the_throw(person.session());
    take_it(&mut person);
    assert!(person.sees("Position x: "));
}

#[derive(Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    from: u32,
    is_fixed: bool,
}

/// Whoever wrote the file, the rest of the project opens, and nothing is written over.
#[test]
fn a_damaged_project_file_is_told_and_kept() {
    const NUMBER: &str = "123456789";
    let (_folder, file) = made(|project| {
        let kept = Kept {
            from: NUMBER.parse().unwrap(),
            is_fixed: true,
        };
        project.set_part("relative", &kept).unwrap();
    });
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.matches(NUMBER).count(), 1);
    for (number, is_read) in [
        ("-1", false),
        ("1.5", false),
        ("\"Trolley\"", false),
        ("1, \"new\": 1", false),
        ("4000000000", true),
    ] {
        std::fs::write(&file, text.replace(NUMBER, number)).unwrap();
        let mut person = open(LAPTOP, &file);
        let before = person.session().project().clone();
        assert!(person.session().tool_columns().is_empty(), "{number}");
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("relative");
        person.press(Key::Enter);
        let is_in_hand = person.session().in_hand() == Some("relative");
        assert_eq!(is_in_hand, is_read, "{number}");
        if is_read {
            assert!(person.sees("The object to measure from is gone"));
        }
        assert_eq!(person.session().project(), &before);
    }
}

/// While something is marked, the line is not drawn over it.
#[test]
fn nothing_is_drawn_once_it_is_put_away() {
    let (_folder, file) = made(|_| ());
    let mut person = open(LAPTOP, &file);
    let shapes = |person: &Person<'_>| person.window.output().shapes.len();
    let before = shapes(&person);
    take_it(&mut person);
    measure_from(&mut person, "from Trolley");
    person.press(Key::Escape);
    person.look();
    assert_eq!(shapes(&person), before);
}

/// From a clip to the motion, with one object at first.
#[test]
fn a_shaking_camera_is_taken_out() {
    let folder = tempdir().unwrap();
    // The other one stands still, and the ball falls beside it.
    let real = |t: f64| {
        let down = PER_METRE * (0.2 * t + 4.905 * t * t);
        [
            Point::new(200.0, 60.0 + 0.4 * down),
            Point::new(480.0, 120.0),
        ]
    };
    let seen = |t: f64| real(t).map(|at| at + shake(t));
    let clip = balls::two_balls(folder.path(), FRAMES, seen);
    let mut person = Person::at(LAPTOP);
    person.drop_file(&clip);
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(LINE[0], LINE[1]);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(seen(0.0)[0]);
    person.wait("tracking to end", |p| p.is_tracked());

    take_it(&mut person);
    assert!(person.sees("There is only one object so far"));
    assert!(person.sees("Did the camera shake"));
    person.press(Key::Escape);
    person.click("Add another object");
    person.click_the_circle_at(seen(0.0)[1]);
    person.wait("tracking to end", |p| p.is_tracked());
    assert_eq!(name(person.session(), 1), "Object B");

    take_it(&mut person);
    measure_from(&mut person, "from Object A");
    person.click("Swap the two");
    let before = person.session().project().clone();
    person.click("Object B stands still, and the camera moves");
    assert_ne!(person.session().project(), &before);
    let session = person.session();
    assert_eq!(session.chosen_object().name, "Object A");
    let (x, y) = (
        column(session, "Relative position along x"),
        column(session, "Relative position along y"),
    );
    let ay = column(session, "Relative acceleration along y");
    let mut held = 0;
    for row in 0..FRAMES {
        let [object, fixed] = real(row as f64 / RATE);
        let away = (object - fixed) * PER_METRE.recip();
        for (column, truth) in [(&x, away.x), (&y, -away.y)] {
            let off = column.value(row).unwrap().value() - truth;
            // The shake is ten times this.
            assert!(off.abs() < 0.003, "{off} in row {row}");
        }
        let ay = ay.value(row).unwrap();
        held += usize::from((ay.value() + 0.4 * 9.81).abs() <= ay.half().unwrap());
    }
    assert!(held >= FRAMES * 9 / 10, "{held}");
}

/// Its numbers, its small graph and a click on that follow the unit of time.
#[test]
fn it_follows_the_units_that_were_chosen() {
    use tracker_core::notation::{self, Decimal, Notation, Style, Time, Units};
    use tracker_core::project::UNITS;
    let (_folder, file) = made(|_| ());
    for size in SIZES {
        let mut person = open(size, &file);
        take_it(&mut person);
        measure_from(&mut person, "from Trolley");
        let columns = person.session().tool_columns().to_vec();
        let units = Units {
            time: Time::Milliseconds,
            ..Units::default()
        };
        let desk = &mut person.window.state_mut().desk.session_mut().unwrap();
        desk.set_part(UNITS, "units", &units).unwrap();
        notation::set_style(Style::with(Decimal::Comma));
        person.look();
        assert_eq!(person.session().tool_columns(), &columns[..]);
        assert!(person.sees("At 0 ms"), "at {size}");
        assert!(
            person.sees("m ms⁻¹") || person.sees("m\u{a0}ms⁻¹"),
            "at {size}"
        );
        let graph = person.window.get_by_label_contains("Small graph of");
        graph.scroll_to_me();
        person.look();
        let graph = person.window.get_by_label_contains("Small graph of").rect();
        person.click_at(graph.center());
        let frame = person.session().frame();
        assert!((10..30).contains(&frame), "frame {frame} at {size}");
        notation::set(Notation::default());
    }
}
