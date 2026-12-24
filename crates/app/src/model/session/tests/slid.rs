//! A circle that may have slid along the object.

use super::*;

const FROM: usize = 12;

/// Followed to the end, with a circle that may have slid from one frame on.
fn slid() -> Session {
    let mut s = session();
    s.use_tool(Some(Tool::Follow));
    s.track(0, circle(place(0)));
    let run = started(&mut s);
    for frame in 0..FRAMES {
        let found = step(frame, Ok(tracked(frame, 0, run)));
        s.follow_step(&tracker_core::follow::Step {
            slid: (frame >= FROM).then_some(FROM),
            ..found
        });
    }
    s.follow_ended();
    s.caught_up();
    s
}

fn told(s: &Session) -> usize {
    let words = Doubt::MayHaveSlid { from: FROM }.to_string();
    s.warnings().iter().filter(|w| **w == words).count()
}

#[test]
fn it_is_told_once_with_or_without_a_curve_and_keeps_the_places() {
    let mut s = slid();
    assert_eq!(s.object().marks.len(), FRAMES);
    assert!(s.project().to_check(0).is_empty());
    for model in [None, Some(Model::Line), Some(Model::Parabola)] {
        s.set_curve(model);
        assert_eq!(told(&s), 1, "{model:?}: {:?}", s.warnings());
        assert!(s.remarks()[0].is_warning);
    }
}

#[test]
fn it_goes_with_the_places_and_comes_back_with_them() {
    let mut s = slid();
    s.show(FROM);
    s.went_wrong_here();
    s.caught_up();
    assert_eq!(told(&s), 0);
    s.undo();
    s.caught_up();
    assert_eq!(told(&s), 1);
    // Followed again from before that frame, and rightly.
    follow(&mut s, FROM - 2, FRAMES);
    s.follow_ended();
    s.caught_up();
    assert_eq!(told(&s), 0);
}

/// A click that leads nowhere is taken back, and all is as it was before.
#[test]
fn a_click_that_is_taken_back_takes_no_warning_with_it() {
    let mut s = slid();
    let before = s.object().clone();
    follow(&mut s, FROM - 2, FROM - 1);
    for frame in FROM - 1..FROM + 9 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    s.caught_up();
    assert_eq!(*s.object(), before);
    assert_eq!(told(&s), 1);
}
