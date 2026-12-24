//! How fast the clip plays, playing it again and again, and going to a place typed.

use super::*;

const LAST: usize = FRAMES - 1;

fn using(start: usize, end: usize) -> Session {
    let mut s = finished();
    s.move_part(End::First, start);
    s.move_part(End::Second, end);
    s.settle();
    s
}

/// The frames shown, one for each tick, until playing ends.
fn played(s: &mut Session, seconds: f64, most: usize) -> Vec<usize> {
    s.play();
    let mut shown = vec![s.frame()];
    while s.is_playing() && shown.len() < most {
        s.tick(seconds, true);
        shown.push(s.frame());
    }
    shown
}

#[test]
fn slower_playing_takes_longer_and_changes_no_time() {
    let mut s = finished();
    let (project, clock) = (s.project().clone(), s.clock(40));
    let mut ticks = |speed| {
        s.set_speed(speed);
        s.show(0);
        played(&mut s, 0.01, 10_000).len() as f64
    };
    let full = ticks(Speed::Full);
    for (speed, times) in [(Speed::Half, 2.0), (Speed::Quarter, 4.0)] {
        let slower = ticks(speed) / full;
        assert!((slower - times).abs() < 0.1, "{speed:?} took {slower}");
    }
    assert_eq!((s.project(), s.clock(40)), (&project, clock));
}

#[test]
fn a_loop_plays_the_part_again_from_its_start_until_it_is_paused() {
    let mut s = using(10, 14);
    s.set_looping(true);
    let shown = played(&mut s, 0.004, 200);
    assert!(s.is_playing());
    let mut turns = shown.clone();
    turns.dedup();
    // Every frame each time round, and none outside.
    for (place, frame) in turns.iter().enumerate() {
        assert_eq!(*frame, 10 + place % 5, "{turns:?}");
    }
    assert!(turns.len() > 15);
    // The last frame has its time on show like the others.
    let count = |frame| shown.iter().filter(|shown| **shown == frame).count();
    assert!(2 * count(14) > count(12), "{shown:?}");

    s.set_looping(false);
    for _ in 0..50 {
        s.tick(0.01, true);
    }
    assert!(!s.is_playing() && s.frame() == 14);
}

#[test]
fn a_loop_of_one_frame_does_no_harm() {
    let mut s = using(20, 20);
    s.set_looping(true);
    assert!(played(&mut s, 0.1, 50).iter().all(|frame| *frame == 20));
    s.pause();
    assert!(!s.is_playing());
}

#[test]
fn a_typed_frame_or_time_is_shown() {
    let mut s = finished();
    s.show(20);
    s.time_zero_here();
    for (text, frame) in [("45", 45), ("0 s", 20), ("0", 0), ("59", LAST)] {
        s.play();
        assert_eq!(s.go_to_typed(text), Ok(()));
        assert_eq!((s.frame(), s.is_playing()), (frame, false), "{text}");
    }
    // What the clock says leads back to its frame, also at both ends.
    for frame in 0..FRAMES {
        let clock = s.clock(frame);
        assert_eq!(s.go_to_typed(&clock), Ok(()));
        assert_eq!(s.frame(), frame, "{clock}");
    }
}

#[test]
fn a_time_typed_in_slow_motion_is_the_time_of_the_graph() {
    let mut s = finished();
    s.set_filmed_at(Some(240.0));
    let clock = s.clock(40);
    s.go_to_typed(&clock).unwrap();
    assert_eq!(s.frame(), 40, "{clock}");
}

#[test]
fn a_place_that_is_not_in_the_clip_is_explained() {
    let mut s = finished();
    s.show(7);
    let why = |s: &mut Session, text: &str| s.go_to_typed(text).unwrap_err();
    assert_eq!(why(&mut s, "60"), "The last frame is 59.");
    let ends = format!("The clip runs from {} to {}.", s.clock(0), s.clock(LAST));
    assert_eq!(why(&mut s, "5 s"), ends);
    assert_eq!(why(&mut s, "-1 s"), ends);
    let example = "Type a frame, such as 45, or a time, such as 1.5 s.";
    assert_eq!(why(&mut s, "ball"), example);
    assert_eq!(s.frame(), 7);
}
