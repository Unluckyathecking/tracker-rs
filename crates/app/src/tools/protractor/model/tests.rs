use super::*;
use crate::model::testing::{opened, session};
use tracker_core::analysis::Distance;
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::synth::Noise;

const CORNER: Point = Point::new(200.0, 300.0);

fn angles(session: &Session) -> Vec<Angle> {
    Angles::of(session).unwrap().all
}

fn add(session: &mut Session, [corner, first, second]: [Point; 3]) {
    Angles::add(session, corner, [first, second]).unwrap();
}

/// A place this far from the corner, in degrees anticlockwise from the right.
fn out(length: f64, degrees: f64) -> Point {
    let way = Point::new(1.0, 0.0).rotated(-degrees.to_radians());
    CORNER + way * length
}

fn sized(session: &mut Session, places: [Point; 3]) -> Result<Measured, String> {
    add(session, places);
    let angle = *angles(session).last().unwrap();
    size(session, &angle)
}

fn with(calibration: Calibration) -> Session {
    let mut opened = opened();
    opened.project.calibration = calibration;
    Session::new(opened)
}

/// A camera leaning by 50 degrees and turned by 30, looking at a wall in metres. It is
/// worked out here from the camera itself, not with the program's own formulas.
fn seen(on_wall: Point) -> Point {
    let (lean, turn) = (50f64.to_radians(), 30f64.to_radians());
    let (x, y) = (on_wall.x - 0.5, on_wall.y - 0.4);
    let (x, z) = (x * turn.cos(), x * turn.sin());
    let (y, z) = (
        y * lean.cos() - z * lean.sin(),
        y * lean.sin() + z * lean.cos(),
    );
    let far = 4.0 + z;
    Point::new(320.0 + 1100.0 * x / far, 240.0 - 1100.0 * y / far)
}

const WALL: [Point; 4] = [
    Point::new(0.0, 0.0),
    Point::new(1.0, 0.0),
    Point::new(1.0, 0.8),
    Point::new(0.0, 0.8),
];

fn rectangle(corners: [Point; 4]) -> Calibration {
    Calibration {
        scale: Some(Scale::Rectangle {
            corners,
            width: 1.0,
            height: 0.8,
        }),
        ..Calibration::pixels(640, 480)
    }
}

/// A corner on the wall and two arms with this angle between them.
fn on_wall(degrees: f64) -> [Point; 3] {
    let corner = Point::new(0.45, 0.3);
    let arm = |length: f64, degrees: f64| {
        corner + Point::new(length, 0.0).rotated(f64::to_radians(degrees))
    };
    [corner, arm(0.4, 20.0), arm(0.35, 20.0 + degrees)]
}

#[test]
fn an_angle_is_the_smaller_one_whichever_arm_is_first() {
    let mut session = session();
    for (first, second, real) in [
        (0.0, 90.0, 90.0),
        (90.0, 0.0, 90.0),
        (170.0, -170.0, 20.0),
        (0.0, 180.0, 180.0),
        (10.0, 10.0, 0.0),
        (-100.0, 37.0, 137.0),
    ] {
        let size = sized(
            &mut session,
            [CORNER, out(100.0, first), out(150.0, second)],
        );
        let size = size.unwrap();
        assert!((size.value - real).abs() < 1e-6, "{real}: {size:?}");
        assert!(size.sigma > 0.0);
    }
    let last = angles(&session)[0];
    assert!(reading(&session, &last).starts_with("90.0"), "{last:?}");
    assert!(reading(&session, &last).ends_with('°'));
}

/// Worked out again by moving each place that was clicked.
#[test]
fn the_uncertainty_follows_from_the_clicks() {
    let places = [CORNER, out(60.0, 15.0), out(200.0, 80.0)];
    let click = session().project().calibration.click_error();
    let expected = |sized: &dyn Fn(usize, Point) -> f64, count| {
        let step = 0.01;
        let mut sum = 0.0;
        for k in 0..count {
            for by in [Point::new(step, 0.0), Point::new(0.0, step)] {
                let change = sized(k, by) - sized(k, by * -1.0);
                sum += (change / (2.0 * step) * click).powi(2);
            }
        }
        sum.sqrt()
    };
    let moved = |k: usize, by: Point| {
        let mut places = places;
        places[k] = places[k] + by;
        sized(&mut session(), places).unwrap().value
    };
    let found = sized(&mut session(), places).unwrap().sigma;
    let real = expected(&moved, 3);
    assert!((found / real - 1.0).abs() < 1e-3, "{found} {real}");

    let (places, corners) = (on_wall(70.0).map(seen), WALL.map(seen));
    let moved = |k: usize, by: Point| {
        let (mut places, mut corners) = (places, corners);
        match k.checked_sub(3) {
            None => places[k] = places[k] + by,
            Some(k) => corners[k] = corners[k] + by,
        }
        let size = sized(&mut with(rectangle(corners)), places);
        size.unwrap().value
    };
    let found = sized(&mut with(rectangle(corners)), places).unwrap().sigma;
    let (real, without) = (expected(&moved, 7), expected(&moved, 3));
    assert!((found / real - 1.0).abs() < 1e-3, "{found} {real}");
    assert!(real > 1.01 * without, "{real} {without}");
}

#[test]
fn a_rectangle_gives_the_real_angle_from_a_tilted_camera() {
    for real in [40.0, 60.0, 90.0, 140.0] {
        let places = on_wall(real).map(seen);
        let in_picture = sized(&mut session(), places).unwrap().value;
        let mut corrected = with(rectangle(WALL.map(seen)));
        let size = sized(&mut corrected, places).unwrap().value;
        assert!((size - real).abs() < 1e-6, "{real}: {size}");
        assert!((in_picture - real).abs() > 3.0, "{real}: {in_picture}");
        assert!(about_camera(&corrected).contains("real angles for arms that lie flat"));
    }
}

#[test]
fn a_corrected_lens_is_not_said_to_be_left_out() {
    let mut session = session();
    assert!(about_uncertainty(&session).contains("a lens that bends the picture"));
    let edge = [(60, 60), (190, 48), (320, 44), (450, 48), (580, 60)];
    let edge = edge.map(|(x, y)| Point::new(f64::from(x), f64::from(y)));
    session.set_edge(&edge).unwrap();
    let about = about_uncertainty(&session);
    assert!(
        about.contains("one straight edge cannot correct"),
        "{about}"
    );
}

/// With every click made again each time, the corners of the rectangle too.
#[test]
fn the_interval_holds_the_real_angle() {
    const RUNS: u32 = 1000;
    let click = session().project().calibration.click_error();
    let mut noise = Noise::new(5);
    for real in [1.0, 35.0, 90.0, 179.0] {
        let mut inside = 0;
        for _ in 0..RUNS {
            let mut shaken =
                |p: Point| seen(p) + Point::new(noise.gaussian(), noise.gaussian()) * click;
            let mut session = with(rectangle(WALL.map(&mut shaken)));
            let size = sized(&mut session, on_wall(real).map(&mut shaken)).unwrap();
            inside += u32::from((size.value - real).abs() < 1.96 * size.sigma);
        }
        let share = f64::from(inside) / f64::from(RUNS);
        assert!((0.92..=0.99).contains(&share), "{real}: {share}");
    }
}

/// Without a correction the picture looks the same whether the camera was tilted or not.
#[test]
fn it_says_when_it_cannot_tell_of_a_tilt() {
    let mut plain = session();
    add(&mut plain, [CORNER, out(100.0, 0.0), out(100.0, 50.0)]);
    let note = columns(&plain)[0].note.clone();
    assert!(note.starts_with("Protractor: "), "{note}");
    assert!(note.contains("only if the camera faced the arms squarely"));
    assert!(note.contains("cannot tell if it did"));

    let marks: Vec<Point> = (0..15)
        .map(|k| Point::new(40.0 + 40.0 * f64::from(k), 420.0))
        .collect();
    let pixels = Calibration::pixels(640, 480);
    let mut marked = with(pixels.with_marks(&marks, 0.1).unwrap().calibration);
    add(&mut marked, [CORNER, out(100.0, 0.0), out(100.0, 50.0)]);
    let note = &columns(&marked)[0].note;
    assert!(note.contains("a tilt along the ruler only"), "{note}");
    assert!(size(&marked, &angles(&marked)[0]).is_ok());
}

/// A length would be wrong then. An angle is the same from any distance.
#[test]
fn the_scale_line_and_its_distance_do_not_change_an_angle() {
    let places = [CORNER, out(100.0, 0.0), out(100.0, 50.0)];
    let before = sized(&mut session(), places).unwrap();
    let mut session = session();
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2".into();
    session.set_length();
    let (line, motion) = (2.5, 2.0);
    session
        .set_distance(Distance::Other { line, motion })
        .unwrap();
    let after = sized(&mut session, places).unwrap();
    assert!((after.value - before.value).abs() < 1e-9);
    assert!((after.sigma - before.sigma).abs() < 1e-6);
}

#[test]
fn where_there_is_no_angle_it_says_why_and_the_table_has_none() {
    let mut near = session();
    let why = sized(&mut near, [CORNER, out(2.0, 0.0), out(100.0, 50.0)]).unwrap_err();
    assert!(why.contains("too close together"), "{why}");
    let column = &columns(&near)[0];
    assert!((0..column.len()).all(|row| column.value(row).is_none()));

    // Along a floor there is a horizon, and nothing of the floor is above it.
    let floor = [
        Point::new(100.0, 460.0),
        Point::new(540.0, 460.0),
        Point::new(400.0, 260.0),
        Point::new(240.0, 260.0),
    ];
    let mut session = with(rectangle(floor));
    let up = [CORNER, Point::new(300.0, 20.0), out(100.0, 0.0)];
    let why = sized(&mut session, up).unwrap_err();
    assert!(why.contains("outside the area"), "{why}");
}

/// A tiny rectangle says next to nothing about places far away from it.
#[test]
fn an_angle_that_could_be_anything_is_not_given() {
    let at = |x, y| Point::new(x, y);
    let tiny = [
        at(300.0, 250.0),
        at(306.0, 250.0),
        at(305.5, 246.0),
        at(300.5, 246.0),
    ];
    let mut session = with(rectangle(tiny));
    let places = [at(20.0, 470.0), at(620.0, 460.0), at(300.0, 260.0)];
    let why = sized(&mut session, places).unwrap_err();
    assert!(why.contains("not known well enough"), "{why}");
}

#[test]
fn each_change_is_one_step_to_undo() {
    let mut session = session();
    add(&mut session, [CORNER, out(90.0, 0.0), out(90.0, 40.0)]);
    add(&mut session, [CORNER, out(90.0, 0.0), out(90.0, 80.0)]);
    let two = angles(&session);
    for x in 1..5 {
        let corner = Point::new(f64::from(x), 50.0);
        Angles::change(&mut session, Angle { corner, ..two[0] }).unwrap();
    }
    session.settle();
    Angles::delete(&mut session, 1).unwrap();
    assert_eq!(angles(&session)[0].name(), "Angle 2");
    session.undo();
    assert_eq!(angles(&session)[0].corner, Point::new(4.0, 50.0));
    session.undo();
    assert_eq!(angles(&session), two);
    session.undo();
    session.undo();
    assert!(angles(&session).is_empty() && session.can_undo().is_none());
    for _ in 0..4 {
        session.redo();
    }
    assert_eq!(angles(&session).len(), 1);
}

#[test]
fn a_slip_is_no_place_and_there_is_a_most() {
    let mut session = session();
    assert_eq!(next_place(&session, &[CORNER], CORNER), None);
    let outside = Point::new(700.0, -3.0);
    let held = next_place(&session, &[CORNER], outside);
    assert_eq!(held, Some(Point::new(640.0, 0.0)));
    let places = [CORNER, out(90.0, 0.0), out(90.0, 40.0)];
    for _ in 0..MOST {
        add(&mut session, places);
    }
    let more = Angles::add(&mut session, places[0], [places[1], places[2]]);
    assert!(more.is_err() && angles(&session).len() == MOST);
}

fn is_refused_and_kept(session: &mut Session) {
    let before = session.project().clone();
    assert!(Angles::of(session).is_err() && columns(session).is_empty());
    let ends = [out(90.0, 0.0), out(90.0, 40.0)];
    assert!(Angles::add(session, CORNER, ends).is_err());
    assert!(Angles::delete(session, 1).is_err());
    let number = 1;
    let corner = CORNER;
    let angle = Angle {
        number,
        corner,
        ends,
    };
    assert!(Angles::change(session, angle).is_err());
    assert_eq!(session.project(), &before);
}

#[test]
fn angles_from_a_file_that_make_no_sense_are_refused_and_kept() {
    let angle = |number, x| Angle {
        number,
        corner: CORNER,
        ends: [out(90.0, 0.0), Point::new(x, 10.0)],
    };
    let off = Angle {
        corner: Point::new(10.0, 481.0),
        ..angle(1, 50.0)
    };
    for all in [
        vec![angle(1, 1e9)],
        vec![angle(1, -5.0)],
        vec![off],
        vec![angle(0, 50.0)],
        vec![angle(2, 50.0), angle(2, 60.0)],
        (1..=60).map(|n| angle(n, 50.0)).collect(),
    ] {
        let mut session = session();
        session.set_part(KEY, "", &Angles { all }).unwrap();
        is_refused_and_kept(&mut session);
    }
}

#[test]
fn an_angle_from_a_later_version_is_left_as_it_is() {
    #[derive(Default, PartialEq, Serialize, Deserialize)]
    struct Later {
        all: Vec<LaterAngle>,
    }
    #[derive(PartialEq, Serialize, Deserialize)]
    struct LaterAngle {
        number: u32,
        corner: Point,
        ends: [Point; 2],
        colour: String,
    }
    let angle = LaterAngle {
        number: 1,
        corner: CORNER,
        ends: [out(90.0, 0.0), out(90.0, 40.0)],
        colour: "red".into(),
    };
    let mut session = session();
    let later = Later { all: vec![angle] };
    session.set_part(KEY, "", &later).unwrap();
    is_refused_and_kept(&mut session);
}
