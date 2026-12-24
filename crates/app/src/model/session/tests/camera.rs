use super::*;
use crate::model::Unit;
use tracker_core::project::Project;

/// A wall, seen by a camera turned to one side and looking up.
fn see(x: f64, y: f64) -> Point {
    let depth = 4.0 + 0.5 * x + 0.3 * y;
    Point::new(320.0 + 600.0 * x / depth, 240.0 - 600.0 * y / depth)
}

/// A poster of 1.2 m by 0.8 m on it, turned by this much.
fn poster(turned: f64) -> [Point; 4] {
    [(-0.6, -0.4), (0.6, -0.4), (0.6, 0.4), (-0.6, 0.4)].map(|(x, y)| {
        let at = Point::new(x, y).rotated(turned);
        see(at.x, at.y)
    })
}

const SIZE: (f64, f64) = (1.2, 0.8);

fn real(s: &Session, a: Point, b: Point) -> Point {
    let mapping = s.project().mapping().unwrap();
    mapping.to_world(b) - mapping.to_world(a)
}

#[test]
fn corners_are_put_in_order_however_they_were_clicked() {
    for turned in [0.0, 0.2, -0.3] {
        let right = poster(turned);
        for k in 0..256 {
            let picks = [k % 4, k / 4 % 4, k / 16 % 4, k / 64];
            if (0..4).all(|k| picks.contains(&k)) {
                assert_eq!(in_order(picks.map(|k| right[k])), right, "{picks:?}");
            }
        }
    }
}

#[test]
fn a_rectangle_gives_real_lengths_and_is_the_scale_of_the_clip() {
    let mut s = session();
    s.set_rectangle(poster(0.0), SIZE, Unit::Metres).unwrap();
    assert!(s.has_rectangle() && s.is_done(Step::Length));
    assert_eq!(s.step(), Step::Object);
    let way = real(&s, see(-1.0, 0.2), see(0.4, 0.9));
    assert!(way.distance(Point::new(1.4, 0.7)) < 1e-9, "{way:?}");

    s.undo();
    assert!(!s.has_rectangle());
    assert_eq!((s.step(), s.aim()), (Step::Length, Aim::Length));
    s.redo();
    assert_eq!((s.has_rectangle(), s.step()), (true, Step::Object));
}

#[test]
fn how_far_out_lengths_could_be_is_told_before_it_is_used() {
    let s = session();
    let found = s.straightened(poster(0.0), SIZE, Unit::Metres).unwrap();
    let [middle, corner] = found.errors;
    assert!(
        0.002 < middle && middle < corner && corner < 0.1,
        "{found:?}"
    );
    // Nothing has been changed yet.
    assert!(!s.has_rectangle() && s.can_undo().is_none());
}

#[test]
fn x_runs_along_the_bottom_of_the_rectangle_until_the_axes_are_turned() {
    let mut s = finished();
    s.turn_axes(0.3);
    let corners = poster(0.2);
    s.set_rectangle(corners, SIZE, Unit::Metres).unwrap();
    assert_eq!(s.step(), Step::Graph);
    let side = real(&s, corners[0], corners[1]);
    assert!(side.distance(Point::new(1.2, 0.0)) < 1e-9, "{side:?}");

    // The arrows show that in the picture.
    s.move_zero(corners[0]);
    let along = |to: Point| {
        let way = to - corners[0];
        way * (1.0 / way.length())
    };
    let axes = s.axes();
    assert!(axes[0].distance(along(corners[1])) < 0.01, "{axes:?}");
    assert!(axes[1].distance(along(corners[3])) < 0.01, "{axes:?}");

    s.point_axes_at(corners[2], false);
    let tilt = s.project().calibration.angle;
    assert!((tilt - (0.8f64 / 1.2).atan()).abs() < 1e-3, "{tilt}");
    s.point_axes_at(corners[3] + Point::new(1.0, 0.0), true);
    assert_eq!(s.project().calibration.angle, std::f64::consts::FRAC_PI_2);
    // Another rectangle keeps what was chosen since.
    s.set_rectangle(poster(0.1), SIZE, Unit::Metres).unwrap();
    assert_eq!(s.project().calibration.angle, std::f64::consts::FRAC_PI_2);
    // Not a length, which counts from the edge of the picture.
    set_length(&mut s, "1");
    assert_eq!(s.project().calibration.angle, 0.0);
}

#[test]
fn without_a_tilt_the_axes_point_as_they_always_did() {
    let mut s = finished();
    for angle in [0.0, 0.4, -2.0] {
        s.turn_axes(angle);
        let [x, y] = s.axes();
        assert!(x.distance(Point::new(angle.cos(), -angle.sin())) < 1e-9);
        assert!(y.distance(Point::new(-angle.sin(), -angle.cos())) < 1e-9);
        let zero = s.project().zero().place;
        s.point_axes_at(zero + x * 50.0, false);
        assert!((s.project().calibration.angle - angle).abs() < 1e-9);
    }
}

#[test]
fn corners_that_make_no_sense_change_nothing() {
    let mut s = finished();
    let before = s.project().clone();
    let [a, b, c, d] = poster(0.0);
    for corners in [[a, c, b, d], [a, b, b, d], [a; 4]] {
        assert!(
            s.set_rectangle(corners, SIZE, Unit::Metres).is_err(),
            "{corners:?}"
        );
    }
    assert_eq!(s.project(), &before);
    // The floor in front of the camera, whose horizon is below the zero point.
    let floor = |x: f64, far: f64| Point::new(320.0 + 300.0 * x / far, 300.0 + 250.0 / far);
    s.move_zero(Point::new(320.0, 100.0));
    let corners = [
        floor(-1.0, 2.0),
        floor(1.0, 2.0),
        floor(1.0, 4.0),
        floor(-1.0, 4.0),
    ];
    let why = s
        .set_rectangle(corners, (2.0, 2.0), Unit::Metres)
        .unwrap_err();
    assert!(why.contains("zero point"), "{why}");
    s.move_zero(Point::new(320.0, 400.0));
    s.set_rectangle(corners, (2.0, 2.0), Unit::Metres).unwrap();
}

#[test]
fn everything_is_measured_in_the_unit_of_the_rectangle() {
    let mut s = session();
    s.set_rectangle(poster(0.0), (120.0, 80.0), Unit::Centimetres)
        .unwrap();
    assert_eq!(s.unit(), Some(Unit::Centimetres));
    let way = real(&s, see(-1.0, 0.2), see(0.4, 0.9));
    assert!(way.distance(Point::new(140.0, 70.0)) < 1e-7, "{way:?}");
    s.change_unit(Unit::Metres);
    let way = real(&s, see(-1.0, 0.2), see(0.4, 0.9));
    assert!(way.distance(Point::new(1.4, 0.7)) < 1e-9, "{way:?}");
}

#[test]
fn removing_the_rectangle_leaves_pixels() {
    let mut s = finished();
    s.set_rectangle(poster(0.0), SIZE, Unit::Metres).unwrap();
    s.remove_rectangle().unwrap();
    assert!(!s.has_rectangle());
    assert_eq!(s.analysis().unit, "px");
    s.undo();
    assert!(s.has_rectangle());
}

/// Points along a level edge, as a lens with this bulge shows them.
fn edge(bulge: f64, height: f64) -> Vec<Point> {
    let mut bent: Project = session().project().clone();
    bent.calibration.lens.bulge = bulge;
    bent.calibration.origin = Some(Point::new(320.0, 240.0));
    let mapping = bent.mapping().unwrap();
    let across = [-280.0, -140.0, 0.0, 140.0, 280.0];
    across
        .map(|x| mapping.to_pixel(Point::new(x, height)))
        .to_vec()
}

#[test]
fn a_bent_edge_corrects_the_lens_and_says_how_well() {
    let mut s = session();
    let found = s.unbent(&edge(-0.12, 190.0)).unwrap();
    let bulge = found.calibration.lens.bulge;
    assert!((bulge + 0.12).abs() < 1e-3, "{bulge}");
    assert!(!found.is_straight && found.note.is_none());
    assert!(0.01 < found.error && found.error < 0.3, "{}", found.error);
    s.set_edge(&edge(-0.12, 190.0)).unwrap();
    // It gives no scale.
    assert!(s.has_edge() && s.step() == Step::Length);
    s.undo();
    assert!(!s.has_edge());
    s.redo();
    s.remove_edge().unwrap();
    assert!(!s.has_edge());
}

#[test]
fn an_edge_that_shows_no_bend_is_told_apart_from_one_that_cannot() {
    let s = session();
    assert!(s.unbent(&edge(0.0, 190.0)).unwrap().is_straight);
    // A lens leaves lines through the middle straight, however bad it is.
    let why = s.unbent(&edge(-0.12, 0.0)).unwrap_err();
    assert!(why.contains("near a side"), "{why}");
    assert!(s.unbent(&edge(-0.12, 190.0)[..2]).is_err());
}

#[test]
fn nothing_is_corrected_while_points_are_arriving() {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 0, 10);
    let before = s.project().calibration.clone();
    assert!(s.set_rectangle(poster(0.0), SIZE, Unit::Metres).is_err());
    assert!(s.set_edge(&edge(-0.12, 190.0)).is_err());
    assert_eq!(s.project().calibration, before);
}
