use super::*;
use crate::model::testing::{session, tracked};
use tracker_core::calibration::Scale;

/// 100 pixels to the metre, by an upright line.
fn scaled() -> Session {
    let mut session = session();
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2".into();
    session.set_length();
    session
}

fn degrees(session: &Session) -> f64 {
    session.project().calibration.angle.to_degrees()
}

fn zero(session: &Session) -> Point {
    session.project().zero().place
}

/// From `from`, 200 pixels at this angle.
fn end(from: Point, angle: f64) -> Point {
    let angle = angle.to_radians();
    from + Point::new(200.0 * angle.cos(), -200.0 * angle.sin())
}

#[test]
fn every_place_and_angle_that_is_taken_can_be_saved() {
    for (x, y) in [(-6400.0, -4800.0), (7040.0, 5280.0), (320.0, 5280.0)] {
        let mut session = scaled();
        session.put_zero(Point::new(x, y)).unwrap();
        assert_eq!(zero(&session), Point::new(x, y));
        assert!(session.project().to_bytes().is_ok());
        let more = Point::new(x * 1.001, y * 1.001);
        assert!(session.put_zero(more).unwrap_err().contains("too far"));
        session.move_zero(more);
        assert!(session.project().to_bytes().is_ok());
    }
    let mut session = scaled();
    for bad in [f64::NAN, f64::INFINITY] {
        assert!(session.put_zero(Point::new(bad, 0.0)).is_err());
        assert!(session.move_zero_by(Point::new(bad, 0.0)).is_err());
        session.move_zero(Point::new(bad, 0.0));
        session.set_axes_angle(bad).unwrap();
        session.turn_axes(bad);
    }
    assert!(session.move_zero_by(Point::new(1e300, 0.0)).is_err());
    assert_eq!(session.project().calibration.origin, None);
    assert_eq!(degrees(&session), 0.0);
}

#[test]
fn zero_moves_by_real_distances_along_tilted_axes() {
    let mut session = scaled();
    session.put_zero(Point::new(300.0, 200.0)).unwrap();
    session.set_axes_angle(PI / 6.0).unwrap();
    session.move_zero_by(Point::new(1.0, 0.0)).unwrap();
    let expected = Point::new(300.0 + 100.0 * (PI / 6.0).cos(), 150.0);
    assert!(zero(&session).distance(expected) < 1e-9);
    session.move_zero_by(Point::new(-1.0, 0.0)).unwrap();
    assert!(zero(&session).distance(Point::new(300.0, 200.0)) < 1e-9);
    // Up along y is up the picture.
    session.set_axes_angle(0.0).unwrap();
    session.move_zero_by(Point::new(0.0, 0.5)).unwrap();
    assert!(zero(&session).distance(Point::new(300.0, 150.0)) < 1e-9);
}

#[test]
fn an_angle_is_kept_within_half_a_turn() {
    let mut session = scaled();
    for (typed, kept) in [
        (12.5, 12.5),
        (180.0, 180.0),
        (-180.0, 180.0),
        (270.0, -90.0),
        (-359.0, 1.0),
        (360.0, 0.0),
    ] {
        session.set_axes_angle(f64::to_radians(typed)).unwrap();
        let told = degrees(&session);
        assert!((told - kept).abs() < 1e-9, "{typed}: {told}");
    }
    // Not even the last digit of a small one changes.
    session.set_axes_angle(0.1).unwrap();
    assert_eq!(session.project().calibration.angle, 0.1);
}

#[test]
fn a_line_turns_the_axes_to_what_it_is_said_to_be() {
    let from = Point::new(300.0, 250.0);
    for (line, meaning, expected) in [
        (3.0, Meaning::Level, 3.0),
        (183.0, Meaning::Level, 3.0),
        (-177.0, Meaning::Level, 3.0),
        (92.0, Meaning::Upright, 2.0),
        (-88.0, Meaning::Upright, 2.0),
        (87.0, Meaning::Upright, -3.0),
        (30.0, Meaning::AlongX, 30.0),
        (-150.0, Meaning::AlongX, -150.0),
    ] {
        // However the axes were turned before.
        for before in [0.0, 1.0, -2.5] {
            let mut session = scaled();
            session.set_axes_angle(before).unwrap();
            let to = end(from, line);
            session.turn_axes_by_line(from, to, meaning).unwrap();
            let told = degrees(&session);
            assert!((told - expected).abs() < 1e-9, "{line} {meaning:?}: {told}");
        }
    }
    let mut session = scaled();
    let short = session.turn_axes_by_line(from, from + Point::new(1.0, 0.0), Meaning::Level);
    assert!(short.unwrap_err().contains("too close together"));
    assert_eq!(degrees(&session), 0.0);
}

#[test]
fn a_line_has_an_angle_with_an_uncertainty() {
    let session = scaled();
    let from = Point::new(300.0, 250.0);
    let line = session.line_angle(from, end(from, 30.0)).unwrap();
    assert!((line.value.to_degrees() - 30.0).abs() < 1e-9);
    // Half a pixel at each end of 200.
    let expected = 0.5 * 2_f64.sqrt() / 200.0;
    assert!((line.sigma / expected - 1.0).abs() < 1e-3, "{line:?}");
}

#[test]
fn the_known_line_is_offered_if_it_is_almost_along_an_axis() {
    let mut session = scaled();
    assert_eq!(session.known_line_off(), None);
    for (angle, axis) in [(-2.0, "y"), (88.5, "x"), (-178.0, "y")] {
        session.set_axes_angle(f64::to_radians(angle)).unwrap();
        let (_, name) = session.known_line_off().unwrap();
        assert_eq!(name, axis, "{angle}");
        session.match_known_line().unwrap();
        let right_angles = degrees(&session) / 90.0;
        assert!((right_angles - right_angles.round()).abs() < 1e-9);
        assert_eq!(session.known_line_off(), None);
    }
    // It was not meant to be along either.
    session.set_axes_angle(0.4).unwrap();
    assert_eq!(session.known_line_off(), None);
}

#[test]
fn a_drag_is_caught_at_level_and_along_the_known_line() {
    let mut session = session();
    let from = Point::new(100.0, 300.0);
    session.draw_line(from, end(from, 37.0));
    session.length_text = "2".into();
    session.set_length();
    let through = |angle: f64| session.angle_through(end(Point::default(), angle), 2.3);
    let degrees = |angle: f64| through(angle).unwrap().to_degrees();
    assert_eq!(through(0.5), Some(0.0));
    assert_eq!(through(89.5), Some(FRAC_PI_2));
    for (pointer, caught) in [(37.4, 37.0), (-142.6, -143.0), (127.4, 127.0)] {
        assert!((degrees(pointer) - caught).abs() < 1e-9, "{pointer}");
    }
    for free in [1.0, 20.0, 38.0, -120.0] {
        assert!((degrees(free) - free).abs() < 1e-9, "{free}");
    }
}

#[test]
fn which_way_is_positive_is_said_in_words() {
    let mut session = scaled();
    for (angle, x, y) in [
        (0.0, "to the right", "upwards"),
        (
            10.0,
            "to the right and a little upwards",
            "upwards and a little to the left",
        ),
        (
            -30.0,
            "to the right and downwards",
            "upwards and to the right",
        ),
        (90.0, "upwards", "to the left"),
        (180.0, "to the left", "downwards"),
    ] {
        session.set_axes_angle(f64::to_radians(angle)).unwrap();
        let told = session.about_directions();
        let expected = format!("x is positive {x}. y is positive {y}. ");
        assert!(told.starts_with(&expected), "{angle}: {told}");
    }
}

/// Of a plane seen at an angle, with corners that are not level in the picture.
#[test]
fn axes_follow_a_tilted_plane() {
    let mut session = session();
    let corners = [
        (100.0, 400.0),
        (500.0, 360.0),
        (450.0, 120.0),
        (140.0, 90.0),
    ];
    session.edit("", |project| {
        project.calibration.scale = Some(Scale::Rectangle {
            corners: corners.map(|(x, y)| Point::new(x, y)),
            width: 2.0,
            height: 1.0,
        });
        project.calibration.origin = Some(Point::new(100.0, 400.0));
    });
    let side = Point::new(400.0, -40.0) * (1.0 / 400.0_f64.hypot(40.0));
    assert!(session.seen_along(0.0).distance(side) < 1e-6);
    let through = session.angle_through(Point::new(200.0, -20.0), 0.0);
    assert!(through.unwrap().abs() < 1e-6);
    // Behind the camera nothing can be measured.
    let refused = (-60..=70).filter(|n| {
        let place = Point::new(320.0, 100.0 * f64::from(*n));
        let before = session.project().clone();
        let Err(why) = session.put_zero(place) else {
            return false;
        };
        assert_eq!(session.project(), &before);
        why.starts_with("Nothing can be measured there")
    });
    assert!(refused.count() > 0);
}

#[test]
fn zero_goes_back_to_the_first_point() {
    let mut session = scaled();
    session.edit("", |p| {
        p.objects[0].marks.insert(3, tracked(3, 3, 1));
    });
    let first = zero(&session);
    session.put_zero(Point::new(-50.0, 20.0)).unwrap();
    session.free_zero();
    assert_eq!(zero(&session), first);
    session.undo();
    assert_eq!(zero(&session), Point::new(-50.0, 20.0));
}
