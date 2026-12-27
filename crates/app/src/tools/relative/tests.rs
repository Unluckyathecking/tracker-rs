//! Relative motion of objects that are known, without a window.

use super::model::KEY;
use super::*;
use crate::model::testing::{RATE, opened};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Mark, Project, TrackedObject};

/// Followed from the first frame on.
fn object(name: &str, at: impl Fn(f64) -> Point) -> TrackedObject {
    let mut object = TrackedObject::new(name);
    for (frame, time) in opened().clip.times.iter().enumerate() {
        let mark = Mark {
            cov: Cov2::round(0.02),
            run: Some(1),
            ..Mark::by_hand(*time, at(*time), 12.0)
        };
        object.marks.insert(frame, mark);
    }
    object
}

fn ball(t: f64) -> Point {
    trolley(t) + Point::new(40.0 * t, -20.0 - 200.0 * t)
}

fn trolley(t: f64) -> Point {
    Point::new(100.0 + 300.0 * t, 400.0)
}

/// With 100 pixels to the metre, and the ball chosen.
fn with(change: impl FnOnce(&mut Project)) -> Session {
    let mut opened = opened();
    let project = &mut opened.project;
    project.objects = vec![object("Ball", ball), object("Trolley", trolley)];
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(100.0, 450.0),
        b: Point::new(500.0, 450.0),
        length: 4.0,
    });
    change(project);
    let mut session = Session::new(opened);
    session.choose_object(0);
    session
}

fn number(session: &Session, name: &str) -> u32 {
    let mut objects = session.objects().iter();
    objects.find(|o| o.name == name).unwrap().number
}

fn measured_from(session: &mut Session, name: &str) {
    let from = number(session, name);
    Settings::set_from(session, Some(from)).unwrap();
}

fn work(session: &Session) -> Result<Work, String> {
    Work::of(session, Settings::of(session).unwrap())
}

fn columns(session: &Session) -> Vec<Column> {
    RelativeMotion::default().columns(session)
}

#[test]
fn the_ball_goes_straight_up_and_a_little_forward_from_the_trolley() {
    let mut session = with(|_| ());
    assert!(columns(&session).is_empty());
    measured_from(&mut session, "Trolley");
    let all = columns(&session);
    let names: Vec<&str> = all.iter().map(|column| column.name.as_str()).collect();
    let expected = [
        "Relative position along x",
        "Relative position along y",
        "Relative velocity along x",
        "Relative velocity along y",
        "Relative acceleration along x",
        "Relative acceleration along y",
    ];
    assert_eq!(names, expected);
    for (column, unit) in all.iter().zip(["m", "m", "m/s", "m/s", "m/s^2", "m/s^2"]) {
        assert_eq!((column.unit.as_str(), column.len()), (unit, 60));
        assert!(
            column
                .note
                .starts_with("Relative motion: measured from Trolley")
        );
    }
    let t = 30.0 / RATE;
    let truth = [0.4 * t, 0.2 + 2.0 * t, 0.4, 2.0, 0.0, 0.0];
    for (column, truth) in all.iter().zip(truth) {
        let value = column.value(30).unwrap();
        assert!((value.value() - truth).abs() < 1e-6, "{}", column.name);
        assert!(value.half().unwrap() > 0.0);
    }
}

/// The names have to stay, as formulas and graphs go by them.
#[test]
fn another_object_or_unit_changes_no_name() {
    let mut session = with(|project| project.objects.push(object("Wall", |_| Point::default())));
    measured_from(&mut session, "Trolley");
    let names = |session: &Session| -> Vec<String> {
        columns(session)
            .into_iter()
            .map(|column| column.name)
            .collect()
    };
    let before = names(&session);
    measured_from(&mut session, "Wall");
    assert_eq!(names(&session), before);
    assert_eq!(before.len(), 6);
}

#[test]
fn frames_that_miss_one_have_no_value() {
    let mut session = with(|project| {
        project.objects[1].marks.remove(&10);
        project.objects[1].left_out.insert(11);
    });
    measured_from(&mut session, "Trolley");
    let found = work(&session).unwrap();
    let empty: Vec<usize> = (0..60).filter(|k| found.rows[*k].is_none()).collect();
    assert_eq!(empty, [10, 11]);
    assert!(found.notes[0].contains("2 points have no value"));
    for column in columns(&session) {
        assert_eq!((column.value(10), column.value(11)), (None, None));
    }
    let trolley = &session.objects()[1];
    let why = |frame| words::missing(&session, &trolley.name, trolley.place, frame);
    assert!(why(10).contains("has no point in this frame"));
    assert!(why(11).contains("is not used"));
}

#[test]
fn places_that_nobody_checked_are_counted_and_marked() {
    let mut session = with(|project| {
        project.objects[0].to_check.insert(4);
        project.objects[1].to_check.insert(9);
    });
    measured_from(&mut session, "Trolley");
    let found = work(&session).unwrap();
    let told = found
        .notes
        .iter()
        .any(|note| note.starts_with("2 places used here"));
    assert!(told, "{:?}", found.notes);
    let columns = columns(&session);
    assert_eq!(columns.len(), 7);
    let tracker_core::table::Cells::Text(words) = &columns[6].cells else {
        panic!("words");
    };
    let marked: Vec<usize> = (0..60).filter(|k| words[*k] == "yes").collect();
    assert_eq!(marked, [4, 9]);
}

#[test]
fn one_place_put_right_by_hand_does_not_put_the_rest_in_doubt() {
    let mut session = with(|project| {
        project.objects[0].marks.get_mut(&20).unwrap().run = None;
    });
    measured_from(&mut session, "Trolley");
    let notes = work(&session).unwrap().notes;
    let told = notes
        .iter()
        .any(|note| note.starts_with("The ± of 1 point takes"));
    assert!(told, "{notes:?}");
}

/// Every third row has a value, and one in three is shown.
#[test]
fn a_long_clip_with_few_values_still_has_a_graph() {
    let mut session = with(|project| {
        project.objects[1].marks.retain(|frame, _| frame % 3 == 1);
    });
    measured_from(&mut session, "Trolley");
    let found = work(&session).unwrap();
    let shown = |most| graph::values(&session, &found, Quantity::Y, most);
    assert_eq!(shown(100).len(), 20);
    assert_eq!(shown(20).len(), 20);
    assert_eq!(shown(10).len(), 10);
}

/// The camera may have moved since the rectangle was marked.
#[test]
fn a_camera_that_moves_needs_a_plain_length() {
    let mut session = with(|_| ());
    measured_from(&mut session, "Trolley");
    Settings::set_fixed(&mut session, true).unwrap();
    assert!(work(&session).is_ok());
    assert!(columns(&session)[0].note.contains("camera is taken out"));
    assert!(columns(&session)[0].note.contains(words::LIMITS));

    let mut session = with(|project| {
        project.calibration.scale = Some(Scale::Rectangle {
            corners: [
                Point::new(80.0, 440.0),
                Point::new(560.0, 400.0),
                Point::new(560.0, 100.0),
                Point::new(80.0, 40.0),
            ],
            width: 2.0,
            height: 1.6,
        });
    });
    measured_from(&mut session, "Trolley");
    assert_eq!(columns(&session).len(), 6, "a camera at rest is fine");
    Settings::set_fixed(&mut session, true).unwrap();
    let why = work(&session).unwrap_err();
    assert!(why.contains("rectangle"), "{why}");
    assert!(columns(&session).is_empty());
}

#[test]
fn it_says_why_there_is_nothing() {
    let mut session = with(|project| project.objects.push(TrackedObject::new("Post")));
    measured_from(&mut session, "Ball");
    assert!(work(&session).unwrap_err().contains("from Ball"));
    measured_from(&mut session, "Post");
    assert!(work(&session).unwrap_err().contains("Post has no points"));
    Settings::set_from(&mut session, Some(77)).unwrap();
    assert_eq!(work(&session).unwrap_err(), words::GONE);
    assert!(columns(&session).is_empty());

    let mut session = with(|project| {
        project.objects[0].marks.retain(|frame, _| *frame < 10);
        project.objects[1].marks.retain(|frame, _| *frame > 10);
    });
    measured_from(&mut session, "Trolley");
    assert!(work(&session).unwrap_err().contains("No frame has"));
}

/// An object keeps its number when one before it is removed.
#[test]
fn removing_another_object_changes_nothing() {
    let mut session = with(|project| {
        let first = object("First", |_| Point::new(5.0, 5.0));
        project.objects.insert(0, first);
    });
    session.choose_object(1);
    measured_from(&mut session, "Trolley");
    let before = columns(&session);
    session.remove_object(0);
    let ball = session.objects().iter().find(|o| o.name == "Ball");
    session.choose_object(ball.unwrap().place);
    let value = |columns: &[Column]| columns[2].value(30).unwrap().value();
    assert!((value(&columns(&session)) - value(&before)).abs() < 1e-9);
}

/// What was said of one object is not said of the next.
#[test]
fn whether_it_stands_still_is_about_one_object() {
    let mut session = with(|_| ());
    measured_from(&mut session, "Trolley");
    Settings::set_fixed(&mut session, true).unwrap();
    measured_from(&mut session, "Trolley");
    assert!(Settings::of(&session).unwrap().is_fixed);
    measured_from(&mut session, "Ball");
    assert!(!Settings::of(&session).unwrap().is_fixed);
    Settings::set_from(&mut session, None).unwrap();
    assert_eq!(Settings::of(&session), Ok(Settings::default()));
    let kept = session.project().tools.contains_key(KEY);
    assert!(!kept, "nothing is left of it");
}

/// It is asked for at every look, and works everything out once.
#[test]
fn it_is_worked_out_once_for_each_change() {
    let mut session = with(|_| ());
    measured_from(&mut session, "Trolley");
    let tool = RelativeMotion::default();
    let first = tool.work(&session).unwrap();
    session.show(20);
    assert!(Rc::ptr_eq(&first, &tool.work(&session).unwrap()));
    session.choose_object(1);
    let other = tool.work(&session).unwrap();
    assert!(!Rc::ptr_eq(&first, &other) && other.is_err());
}
