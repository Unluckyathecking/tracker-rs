use super::*;
use tracker_core::project::Mark;
use tracker_core::track::Object;

fn outline(x: f64, radius: f64) -> Object {
    Object {
        centre: Point::new(x, 100.0),
        radius,
        plane: 0,
    }
}

/// A click that could mean a ball, the board behind it, or something beside them.
fn unclear() -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    s.show(5);
    s.click(5, Point::new(100.0, 100.0));
    s.take_jobs();
    s.unclear(vec![
        outline(150.0, 80.0),
        outline(100.0, 20.0),
        outline(400.0, 20.0),
    ]);
    s
}

fn target(s: &mut Session) -> (Point, Option<f64>) {
    match s.take_jobs()[..] {
        [.., Job::Follow { target, .. }] => (target.at, target.radius),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_click_chooses_the_smallest_outline_around_it() {
    for (x, chosen) in [
        // The board is around the ball too.
        (105.0, Some(outline(100.0, 20.0))),
        (180.0, Some(outline(150.0, 80.0))),
        // Just outside one, as a hand that aims at the line itself may be.
        (426.0, Some(outline(400.0, 20.0))),
        (428.0, None),
    ] {
        let mut s = unclear();
        assert_eq!((s.aim(), s.frame()), (Aim::Outline, 5));
        assert!(s.object().marks.is_empty());
        let at = Point::new(x, 100.0);
        assert_eq!(s.outline_at(at), chosen, "{x}");
        s.click(5, at);
        let given = chosen.map_or((at, None), |o| (o.centre, Some(o.radius)));
        assert_eq!(target(&mut s), given, "{x}");
    }
}

#[test]
fn the_outlines_stay_until_one_can_be_tracked() {
    let mut s = unclear();
    s.click(5, Point::new(100.0, 100.0));
    s.follow_ended();
    assert_eq!(s.aim(), Aim::Outline);
    // In another frame a click means what it always does.
    s.show(6);
    assert_eq!(s.aim(), Aim::Object(Tool::Follow));
    s.show(5);
    s.click(5, Point::new(100.0, 100.0));
    let run = started(&mut s);
    s.follow_step(&step(5, Ok(tracked(5, 5, run))));
    s.follow_ended();
    assert!(s.outlines().is_none());
    // The user has seen this size already.
    assert!(!s.asks_size());
}

#[test]
fn undo_takes_back_the_click_that_was_unclear() {
    let mut s = unclear();
    assert_eq!(s.can_undo(), Some("click"));
    s.undo();
    assert_eq!(s.aim(), Aim::Object(Tool::Follow));
    assert!(s.is_done(Step::Length));
}

#[test]
fn the_wrong_size_is_taken_back_in_one_step_even_while_tracking() {
    let mut s = session();
    set_length(&mut s, "1");
    s.use_tool(Some(Tool::Mark));
    s.click(3, place(3));
    s.use_tool(Some(Tool::Follow));
    let run = follow(&mut s, 10, 20);
    assert!(s.asks_size() && s.shows_size() && s.is_following());
    s.refuse_size();
    assert_eq!(frames(&s), [3]);
    assert_eq!((s.aim(), s.frame()), (Aim::Circle, 10));
    // What was on its way when the run was stopped changes nothing.
    s.follow_step(&step(20, Ok(tracked(20, 10, run))));
    assert_eq!(frames(&s), [3]);

    s.undo();
    assert_eq!(frames(&s).len(), 11);
    assert!(s.asks_size());
    s.refuse_size();
    s.draw_circle(place(10), place(10) + Point::new(0.0, 9.0));
    s.finish_circle(10);
    assert_eq!(target(&mut s), (place(10), Some(9.0)));
}

#[test]
fn later_tracking_stays_when_an_earlier_size_was_wrong() {
    let mut s = lost();
    follow(&mut s, 30, FRAMES);
    s.follow_ended();
    s.refuse_size();
    assert_eq!(frames(&s), (30..FRAMES).collect::<Vec<_>>());
    assert!(s.object().missed.is_empty() && s.object().to_check.is_empty());
}

#[test]
fn a_size_is_asked_about_once() {
    let mut s = lost();
    assert!(s.asks_size() && !s.shows_size());
    s.show_size();
    assert!(s.shows_size());
    assert_eq!(s.frame(), 0);
    s.agree_to_size();
    assert!(!s.asks_size());
    // The same object again, after it was lost.
    follow(&mut s, 30, FRAMES);
    assert!(!s.asks_size());
}

/// The next picture might have shown that it was already lost.
#[test]
fn stopping_while_the_object_is_fast_asks_to_check_the_last_places() {
    let stopped = |by: f64| {
        let mut s = session();
        s.skip_length();
        let run = follow(&mut s, 0, 1);
        for frame in 1..10 {
            // Its radius is 12.
            let mark = Mark {
                pixel: place(0) + Point::new(by * frame as f64, 0.0),
                ..tracked(frame, 0, run)
            };
            s.follow_step(&step(frame, Ok(mark)));
        }
        s.stop();
        s
    };
    let mut fast = stopped(25.0);
    assert_eq!(fast.project().to_check(0), [5, 6, 7, 8, 9]);
    // Still one step to undo.
    fast.undo();
    assert!(frames(&fast).is_empty());
    assert!(stopped(23.0).project().to_check(0).is_empty());
}
