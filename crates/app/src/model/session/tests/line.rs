//! The line along the known length, once it is there.

use super::*;
use crate::model::End;
use tracker_core::calibration::Scale;

fn length(s: &Session) -> f64 {
    let (a, b) = s.line().unwrap();
    a.distance(b)
}

fn last(s: &Session) -> f64 {
    s.graph().dots.last().unwrap().value
}

#[test]
fn moving_the_line_never_changes_the_scale() {
    let mut s = finished();
    let (before, was) = (s.project().clone(), last(&s));
    let far = Point::new(1e6, 1e6);
    for by in [Point::new(3.0, -4.0), far, Point::new(-1e6, -1e6)] {
        s.move_line(by);
        assert!((length(&s) - 100.0).abs() < 1e-9, "{by:?}");
        assert!((last(&s) - was).abs() < 1e-9 * was.abs(), "{by:?}");
    }
    assert_eq!(s.line().unwrap().0, Point::new(0.0, 0.0));
    s.move_line(far);
    let corner = Point::new(s.clip.width as f64, s.clip.height as f64);
    assert_eq!(s.line().unwrap().1, corner);
    s.settle();
    // All of one drag is one step to undo.
    assert_eq!(s.can_undo(), Some("moving the line"));
    s.undo();
    assert_eq!(s.project(), &before);
    assert_eq!(s.step(), Step::Graph);
}

#[test]
fn a_line_without_a_length_moves_too() {
    let mut s = finished();
    let before = s.project().clone();
    s.draw_line(Point::new(10.0, 10.0), Point::new(60.0, 10.0));
    s.move_line(Point::new(5.0, 7.0));
    let moved = (Point::new(15.0, 17.0), Point::new(65.0, 17.0));
    assert_eq!(s.line(), Some(moved));
    assert_eq!(s.project(), &before);
}

#[test]
fn a_line_from_a_file_can_be_outside_the_picture() {
    let mut s = finished();
    let (a, b) = (Point::new(-50.0, -10.0), Point::new(-50.0, 1e6));
    s.edit("known length", |p| {
        p.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
    });
    s.move_line(Point::new(-5.0, 5.0));
    assert_eq!(s.line(), Some((a, b)));
    s.move_line(Point::new(5.0, 0.0));
    assert_eq!(s.line().unwrap().0.x, -45.0);
}

#[test]
fn moving_an_end_changes_the_scale_and_not_the_length() {
    let mut s = finished();
    let was = last(&s);
    s.move_end(End::Second, Point::new(50.0, 150.0));
    s.settle();
    assert!((last(&s) - 2.0 * was).abs() < 1e-9 * was.abs());
    assert_eq!(s.length_text, "1");
    s.undo();
    assert_eq!(last(&s), was);
}

#[test]
fn hiding_the_line_is_saved_and_changes_nothing_else() {
    let mut s = finished();
    assert!(!s.is_line_hidden());
    let graph = s.graph();
    s.hide_line(true).unwrap();
    assert!(s.is_line_hidden() && s.is_unsaved());
    assert_eq!(s.graph(), graph);
    // A new length does not bring it back.
    set_length(&mut s, "2");
    assert!(s.is_line_hidden());
    s.undo();
    s.undo();
    assert!(!s.is_line_hidden());
    assert_eq!(s.step(), Step::Graph);
}

/// Or an older program would delete what a newer one saved.
#[test]
fn what_a_later_version_kept_about_the_line_is_left_alone() {
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Later {
        hidden: bool,
        from_a_later_version: u32,
    }
    let mut s = finished();
    let later = Later {
        hidden: true,
        from_a_later_version: 1,
    };
    s.set_part("length line", "", &later).unwrap();
    let before = s.project().clone();
    assert!(s.hide_line(true).is_err() && s.hide_line(false).is_err());
    assert_eq!(s.project(), &before);
    assert!(!s.is_line_hidden());
}
