use super::*;
use crate::model::testing::session;
use crate::model::{Step, Unit};

fn draw_line(session: &mut Session) {
    session.draw_line(Point::new(100.0, 400.0), Point::new(300.0, 400.0));
    session.length_text = "50 cm".into();
    session.set_length();
}

const CORNERS: [Point; 4] = [
    Point::new(100.0, 400.0),
    Point::new(400.0, 380.0),
    Point::new(390.0, 120.0),
    Point::new(110.0, 100.0),
];

/// As a wide lens shows the top of a wall.
fn edge() -> Vec<Point> {
    [
        (60.0, 60.0),
        (190.0, 48.0),
        (320.0, 44.0),
        (450.0, 48.0),
        (580.0, 60.0),
    ]
    .map(|(x, y)| Point::new(x, y))
    .to_vec()
}

#[test]
fn a_share_is_told_as_well_as_it_is_known() {
    for (share, told) in [
        (0.0123, "1.2 %"),
        (0.25, "25 %"),
        (0.0001, "less than 0.1 %"),
        (3.0, "more than 100 %"),
        (f64::INFINITY, "more than 100 %"),
        (f64::NAN, "more than 100 %"),
    ] {
        assert_eq!(percent(share), told);
    }
}

#[test]
fn it_says_which_scale_counts() {
    let mut s = session();
    assert!(in_use(&s).contains("in pixels"));
    draw_line(&mut s);
    assert_eq!(
        in_use(&s),
        "In use now: Lengths come from your line of 50 cm."
    );
    let found = s.straightened(CORNERS, (1.0, 0.9), Unit::Metres).unwrap();
    assert!(
        found
            .note
            .unwrap()
            .contains("takes the place of the length")
    );
    s.set_rectangle(CORNERS, (1.0, 0.9), Unit::Metres).unwrap();
    assert!(in_use(&s).contains("your rectangle of 1 by 0.9 m"));
    s.set_edge(&edge()).unwrap();
    assert!(in_use(&s).contains("rectangle") && in_use(&s).ends_with("The lens is corrected."));
}

#[test]
fn a_new_line_takes_the_place_of_the_rectangle_and_undo_brings_it_back() {
    let mut s = session();
    s.set_rectangle(CORNERS, (1.0, 0.9), Unit::Metres).unwrap();
    assert_eq!(s.step(), Step::Object);
    s.turn_axes(0.2);
    s.settle();
    let before = s.project().clone();
    s.go_to(Step::Length);
    assert!(!s.drops_rectangle());
    s.draw_line(Point::new(100.0, 400.0), Point::new(300.0, 400.0));
    assert!(s.drops_rectangle());
    // Nothing has changed until the length is given.
    assert_eq!(s.project(), &before);
    s.length_text = "0.5 m".into();
    s.set_length();
    let now = &s.project().calibration;
    assert!(!now.has_rectangle() && now.angle == 0.0);
    s.undo();
    assert_eq!(s.project(), &before);
}

/// The first time it gives the scale, undo goes back to asking for one.
#[test]
fn undo_goes_back_to_the_step_of_the_length() {
    let mut s = session();
    s.set_rectangle(CORNERS, (1.0, 0.9), Unit::Metres).unwrap();
    s.undo();
    assert_eq!(s.step(), Step::Length);
    s.redo();
    assert_eq!(s.step(), Step::Object);
    assert!(s.project().calibration.has_rectangle());
}

#[test]
fn a_rectangle_that_leaves_zero_behind_the_camera_is_refused() {
    let mut s = session();
    // The floor, with its horizon a quarter of the way down the picture.
    let floor = |x: f64, far: f64| Point::new(320.0 + 300.0 * x / far, 120.0 + 400.0 / far);
    let corners = [
        floor(-1.0, 2.0),
        floor(1.0, 2.0),
        floor(1.0, 4.0),
        floor(-1.0, 4.0),
    ];
    s.move_zero(Point::new(320.0, 60.0));
    s.settle();
    let why = s
        .set_rectangle(corners, (2.0, 2.0), Unit::Metres)
        .unwrap_err();
    assert!(why.contains("zero point"), "{why}");
    s.move_zero(Point::new(320.0, 300.0));
    s.set_rectangle(corners, (2.0, 2.0), Unit::Metres).unwrap();
}

#[test]
fn the_axes_turn_with_the_tilted_view() {
    let mut s = session();
    s.set_rectangle(CORNERS, (1.0, 0.9), Unit::Metres).unwrap();
    s.move_zero(CORNERS[0]);
    s.point_axes_at(CORNERS[2], false);
    // To the opposite corner of the real rectangle.
    let angle = s.project().calibration.angle;
    assert!((angle - 0.9f64.atan2(1.0)).abs() < 1e-3, "{angle}");
    let [along, _] = s.project().axes();
    let way = CORNERS[2] - CORNERS[0];
    assert!(
        along.distance(way * (1.0 / way.length())) < 1e-3,
        "{along:?}"
    );
    // Nearly along the bottom is along it.
    s.point_axes_at(CORNERS[1] + Point::new(0.0, -6.0), true);
    assert_eq!(s.project().calibration.angle, 0.0);
}

/// The graph says why there are no numbers, and the point can be dragged back.
#[test]
fn a_zero_dragged_past_the_horizon_leaves_no_numbers() {
    let mut s = session();
    let floor = |x: f64, far: f64| Point::new(320.0 + 300.0 * x / far, 120.0 + 400.0 / far);
    let corners = [(-1.0, 2.0), (1.0, 2.0), (1.0, 4.0), (-1.0, 4.0)];
    let corners = corners.map(|(x, far)| floor(x, far));
    s.set_rectangle(corners, (2.0, 2.0), Unit::Metres).unwrap();
    s.move_zero(floor(0.0, 3.0));
    assert_eq!(s.problem(), None);
    s.move_zero(Point::new(320.0, 60.0));
    assert!(s.problem().unwrap().contains("Move the zero point"));
    assert!(s.analysis().rows.is_empty());
    s.move_zero(floor(0.0, 3.0));
    assert_eq!(s.problem(), None);
}

/// Only the user knows which side was measured.
#[test]
fn the_sides_stay_as_they_were_told() {
    let mut s = session();
    let turned = [CORNERS[1], CORNERS[2], CORNERS[3], CORNERS[0]];
    s.set_rectangle(turned, (0.9, 1.0), Unit::Metres).unwrap();
    let Some(Scale::Rectangle { corners, .. }) = s.project().calibration.scale else {
        panic!("no rectangle")
    };
    assert_eq!(corners, turned);
}

#[test]
fn the_length_in_use_has_the_comma_that_was_chosen() {
    use tracker_core::notation::{Decimal, Notation, Style, within};
    let mut session = session();
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2.45".into();
    session.set_length();
    assert!(in_use(&session).contains("your line of 2.45 m."));
    let notation = Notation {
        style: Style::with(Decimal::Comma),
        ..Notation::default()
    };
    within(notation, || {
        let said = in_use(&session);
        assert!(said.contains("your line of 2,45 m."), "{said}");
    });
}
