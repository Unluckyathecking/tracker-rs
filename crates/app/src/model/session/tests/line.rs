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

/// Or the length typed for it would become that of the line in use.
#[test]
fn a_new_line_that_goes_takes_what_was_typed_with_it() {
    let (a, b) = (Point::new(10.0, 10.0), Point::new(60.0, 10.0));
    type Act = fn(&mut Session);
    let ways: [(&str, Act); 5] = [
        ("undo", Session::undo),
        ("redo", Session::redo),
        ("a tool", |s| {
            s.pick_up("tool");
            s.put_away();
        }),
        ("another object", |s| {
            s.choose_object(1 - s.chosen_object().place);
        }),
        ("a slip", |s| {
            s.draw_line(Point::default(), Point::default());
            s.finish_line();
        }),
    ];
    for (name, way) in ways {
        let mut s = objects::two();
        s.hide_line(true).unwrap();
        s.undo();
        let before = s.project().calibration.clone();
        s.go_to(Step::Length);
        s.draw_line(a, b);
        s.finish_line();
        s.length_text = "200 cm".into();
        s.retyped("1");
        way(&mut s);
        assert!(!s.is_drafting(), "{name}");
        let shown = (s.step(), s.length_text.as_str(), s.length_unit);
        assert_eq!(shown, (Step::Length, "1", Unit::Metres), "{name}");
        s.set_length();
        assert_eq!(s.project().calibration, before, "{name}");
    }
}

/// A slip of the hand is no new line.
#[test]
fn a_slip_leaves_what_was_typed_for_the_line_in_use() {
    let mut s = finished();
    // One that was waiting before makes no difference.
    s.go_to(Step::Length);
    s.draw_line(Point::new(10.0, 10.0), Point::new(60.0, 10.0));
    s.finish_line();
    s.undo();
    s.length_text = "2".into();
    for _ in 0..2 {
        s.draw_line(Point::default(), Point::default());
        s.finish_line();
        assert_eq!((s.is_drafting(), s.length_text.as_str()), (false, "2"));
    }
    let was = last(&s);
    s.set_length();
    assert!((last(&s) - 2.0 * was).abs() < 1e-9 * was.abs());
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

/// Five marks up a ruler, half a metre apart, as another program can set them.
fn marked() -> Session {
    let mut s = finished();
    let mark = |k: u8| Point::new(50.0, 300.0 - 50.0 * f64::from(k));
    let marks: Vec<Point> = (0..5).map(mark).collect();
    s.edit("ruler", |p| {
        let set = p.calibration.with_marks(&marks, 0.5);
        p.calibration = set.unwrap().calibration;
    });
    s
}

#[test]
fn marks_along_a_ruler_go_with_the_line() {
    let marks = |s: &Session| s.project().calibration.marks_between.clone();
    let mut s = marked();
    let (was, by) = (last(&s), Point::new(30.0, 10.0));
    let moved: Vec<Point> = marks(&s).iter().map(|mark| *mark + by).collect();
    assert_eq!(moved.len(), 3);
    s.move_line(by);
    assert_eq!(marks(&s), moved);
    // Left behind, they would not fit a straight ruler.
    assert_eq!(s.problem(), None);
    assert!((last(&s) / was - 1.0).abs() < 0.01);
    // One end alone leaves them, and a new line has none.
    s.move_end(End::Second, Point::new(80.5, 110.0));
    assert_eq!(marks(&s), moved);
    assert!(!s.drops_marks());
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    assert!(s.drops_marks());
    s.length_text = "1".into();
    s.set_length();
    assert_eq!((marks(&s), s.problem()), (vec![], None));
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    assert!(!s.drops_marks());
}

/// Or the window would promise that moving the line changes no results.
#[test]
fn a_corrected_picture_has_no_even_scale() {
    let mut s = finished();
    assert!(s.is_scale_even() && !marked().is_scale_even());
    s.edit("lens", |p| p.calibration.lens.bulge = 0.1);
    assert!(!s.is_scale_even());
    let was = last(&s);
    s.move_line(Point::new(200.0, 100.0));
    assert!((length(&s) - 100.0).abs() < 1e-9);
    assert!((last(&s) / was - 1.0).abs() > 1e-3);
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
