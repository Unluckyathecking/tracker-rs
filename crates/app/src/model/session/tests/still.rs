//! An object that hardly moved, which may be what is behind the right one.

use super::*;
use tracker_core::project::Mark;

/// The marks of a run that stays where it began.
fn stay(s: &mut Session, start: usize, end: usize) {
    let run = started(s);
    for frame in start..end {
        let mark = Mark {
            pixel: place(start),
            ..tracked(frame, start, run)
        };
        s.follow_step(&step(frame, Ok(mark)));
    }
}

fn told(s: &Session) -> usize {
    let words = Doubt::HardlyMoved.to_string();
    s.warnings().iter().filter(|w| **w == words).count()
}

#[test]
fn it_is_the_first_warning_with_or_without_a_curve() {
    let mut s = session();
    s.use_tool(Some(Tool::Follow));
    s.track(0, circle(place(0)));
    stay(&mut s, 0, FRAMES);
    // It may still be about to move.
    s.caught_up();
    assert_eq!(told(&s), 0);
    s.follow_ended();
    s.caught_up();
    let first = |s: &Session| {
        assert_eq!(told(s), 1, "{:?}", s.warnings());
        assert_eq!(s.warnings()[0], Doubt::HardlyMoved.to_string());
        assert!(s.remarks()[0].is_warning);
    };
    first(&s);
    for model in [Model::Line, Model::Parabola, Model::Sine] {
        s.set_curve(Some(model));
        first(&s);
    }
    assert_eq!(told(&finished()), 0);
}

/// Followed at rest up to this frame, and then lost.
fn lost_at(frame: usize) -> Session {
    let mut s = session();
    s.use_tool(Some(Tool::Follow));
    s.track(0, circle(place(0)));
    stay(&mut s, 0, frame);
    for missing in frame..frame + 10 {
        missed(&mut s, missing, Miss::Unlike);
    }
    s.follow_ended();
    s.caught_up();
    s
}

#[test]
fn it_comes_before_the_places_to_check_and_both_are_told() {
    let mut s = lost_at(20);
    s.set_curve(Some(Model::Line));
    let warnings = s.warnings();
    assert_eq!(warnings[0], Doubt::HardlyMoved.to_string());
    let next = "The curve uses 5 unchecked places.";
    assert!(warnings[1].starts_with(next), "{warnings:?}");
}

/// Too few to say that nothing moved, but all except the click are to be checked.
#[test]
fn a_few_places_before_a_loss_are_to_be_checked_instead() {
    let mut s = lost_at(4);
    s.set_curve(Some(Model::Line));
    assert_eq!(told(&s), 0);
    assert_eq!(s.project().to_check(0), [1, 2, 3]);
    let first = "The curve uses 3 unchecked places.";
    assert!(s.warnings()[0].starts_with(first), "{:?}", s.warnings());
}

/// Each time the ball is right in the frame that was clicked, and wrong in the next.
#[test]
fn it_is_told_after_it_went_wrong_twice_at_once() {
    let mut s = session();
    for frame in [0, 1] {
        follow(&mut s, frame, FRAMES);
        s.follow_ended();
        s.caught_up();
        s.show(frame + 1);
        s.went_wrong_here();
        assert_eq!(frames(&s), (0..=frame).collect::<Vec<_>>());
    }
    s.track(2, circle(place(2)));
    stay(&mut s, 2, FRAMES);
    s.follow_ended();
    s.caught_up();
    assert_eq!(frames(&s).len(), FRAMES);
    assert_eq!(told(&s), 1, "{:?}", s.warnings());
}
