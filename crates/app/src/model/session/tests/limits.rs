//! The limits of the graphs stay around the same part of the motion, or go.

use super::*;
use crate::model::Limits;

const X: [f64; 2] = [0.2, 0.6];
const Y: [f64; 2] = [0.5, 1.5];
const BOTH: Limits = Limits {
    x: Some(X),
    y: Some(Y),
};
const GRAPHS: [&str; 3] = ["y", "vy", "speed"];

/// With the same limits for a position, a velocity and a speed.
fn limited(length: &str) -> Session {
    let mut s = finished();
    set_length(&mut s, length);
    for graph in GRAPHS {
        s.set_limits(graph, BOTH).unwrap();
    }
    s
}

fn limits(s: &Session) -> [Limits; 3] {
    GRAPHS.map(|graph| s.limits_of(graph))
}

fn retype(s: &mut Session, length: &str) {
    s.length_text = length.into();
    s.set_length();
}

const ONLY_X: Limits = Limits {
    x: Some(X),
    y: None,
};
const ONLY_Y: Limits = Limits {
    x: None,
    y: Some(Y),
};

/// What was done is taken back together with what it did to the limits.
fn assert_undone(s: &mut Session) {
    s.undo();
    assert_eq!(limits(s), [BOTH; 3]);
}

#[test]
fn another_unit_turns_them_however_it_is_chosen() {
    let ways: [fn(&mut Session); 2] = [
        |s| s.change_unit(Unit::Centimetres),
        |s| retype(s, "100 cm"),
    ];
    for way in ways {
        let mut s = limited("1 m");
        way(&mut s);
        let y = Some([50.0, 150.0]);
        assert_eq!(limits(&s), [Limits { x: Some(X), y }; 3]);
        assert_undone(&mut s);
        // The box for the length goes back as well.
        assert_eq!(s.typed_length().unwrap(), (1.0, Unit::Metres));
        s.redo();
        assert_eq!(limits(&s), [Limits { x: Some(X), y }; 3]);
        assert_eq!(s.typed_length().unwrap(), (100.0, Unit::Centimetres));
    }
}

#[test]
fn undoing_a_change_of_unit_stays_on_the_graph_on_show() {
    let mut s = finished();
    set_length(&mut s, "1 m");
    s.set_limits("vy", BOTH).unwrap();
    s.draw(Kind::Position, Way::Across);
    s.change_unit(Unit::Centimetres);
    s.undo();
    assert_eq!(s.graph_name(), "x");
}

#[test]
fn another_length_leaves_only_the_times() {
    let ways: [fn(&mut Session); 2] = [
        |s| retype(s, "2 m"),
        |s| {
            s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 220.0));
            retype(s, "1 m");
        },
    ];
    for way in ways {
        let mut s = limited("1 m");
        way(&mut s);
        assert_eq!(limits(&s), [ONLY_X; 3]);
        assert_undone(&mut s);
    }
}

#[test]
fn a_length_after_zooming_in_pixels_leaves_only_the_times() {
    let mut s = session();
    s.skip_length();
    follow(&mut s, 0, FRAMES);
    s.follow_ended();
    s.caught_up();
    s.set_limits("y", BOTH).unwrap();
    set_length(&mut s, "1 m");
    assert_eq!(s.limits_of("y"), ONLY_X);
}

#[test]
fn moving_or_turning_the_axes_drops_what_depends_on_them() {
    let mut s = limited("1 m");
    s.move_zero(Point::new(10.0, 20.0));
    s.settle();
    assert_eq!(limits(&s), [ONLY_X, BOTH, BOTH]);
    assert_undone(&mut s);
    s.turn_axes(0.5);
    s.settle();
    assert_eq!(limits(&s), [ONLY_X, ONLY_X, BOTH]);
    assert_undone(&mut s);
}

#[test]
fn another_time_zero_moves_them_and_another_filming_speed_drops_them() {
    let mut s = limited("1 m");
    let zero = s.project().zero().time;
    s.show(3);
    s.time_zero_here();
    let later = s.project().zero().time - zero;
    assert!(later > 0.0);
    for limits in limits(&s) {
        let x = limits.x.unwrap();
        let is_near = |k: usize| (X[k] - later - x[k]).abs() < 1e-3;
        assert!(is_near(0) && is_near(1), "{x:?}");
        assert_eq!(limits.y, Some(Y));
    }
    assert_undone(&mut s);
    s.set_filmed_at(Some(240.0));
    s.settle();
    assert_eq!(limits(&s), [ONLY_Y, Limits::default(), Limits::default()]);
    assert_undone(&mut s);
}

#[test]
fn a_change_that_moves_no_number_leaves_them() {
    let mut s = limited("1 m");
    s.set_window(7);
    s.settle();
    assert_eq!(limits(&s), [BOTH; 3]);
}

/// Every point that arrives is on the graph, and no press is needed for it.
#[test]
fn while_points_arrive_all_are_in_view() {
    let mut s = limited("1 m");
    s.show(0);
    s.track(0, circle(place(0)));
    let run = started(&mut s);
    s.follow_step(&step(0, Ok(tracked(0, 0, run))));
    assert!(!s.is_settled());
    assert_eq!(limits(&s), [Limits::default(); 3]);
}
