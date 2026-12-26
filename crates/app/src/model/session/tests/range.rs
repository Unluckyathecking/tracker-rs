//! Using a part of the clip, and choosing where time counts from.

use super::objects::two;
use super::*;
use std::num::NonZeroUsize;
use tracker_core::project::ClipRange;

const LAST: usize = FRAMES - 1;

fn trimmed(start: usize, end: usize) -> Session {
    let mut s = finished();
    s.move_part(End::First, start);
    s.move_part(End::Second, end);
    s.settle();
    s
}

fn used(s: &Session) -> Vec<usize> {
    s.graph().dots.iter().map(|dot| dot.frame).collect()
}

fn following(s: &mut Session) -> (usize, usize) {
    match s.take_jobs()[..] {
        [.., Job::Follow { start, end, .. }] => (start, end),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn the_whole_clip_is_used_until_an_end_is_moved() {
    let mut s = finished();
    let before = s.project().clone();
    assert_eq!((s.used_part(), s.is_trimmed()), ((0, LAST), false));
    s.move_part(End::First, 0);
    s.move_part(End::Second, 999);
    assert_eq!(s.project(), &before);
    assert_eq!(s.can_undo(), Some("tracking"));

    s.move_part(End::First, 12);
    assert_eq!((s.used_part(), s.frame()), ((12, LAST), 12));
    s.move_part(End::Second, 40);
    assert_eq!((s.used_part(), s.frame()), ((12, 40), 40));
    assert_eq!(used(&s), Vec::from_iter(12..=40));
    // Nothing is thrown away.
    assert_eq!(frames(&s).len(), FRAMES);
    s.use_whole_clip();
    assert_eq!(s.project(), &before);
    assert_eq!(used(&s).len(), FRAMES);
}

#[test]
fn a_whole_drag_of_an_end_is_undone_at_once() {
    let mut s = finished();
    for frame in 1..=20 {
        s.move_part(End::First, frame);
    }
    s.settle();
    for _ in 0..3 {
        s.step_part(End::Second, -1);
    }
    s.settle();
    assert_eq!(s.used_part(), (20, LAST - 3));
    s.undo();
    assert_eq!(s.used_part(), (20, LAST));
    s.undo();
    assert_eq!((s.used_part(), used(&s).len()), ((0, LAST), FRAMES));
    s.redo();
    assert_eq!((s.used_part(), used(&s)[0]), ((20, LAST), 20));
}

#[test]
fn the_ends_do_not_pass_each_other() {
    let mut s = trimmed(20, 40);
    s.move_part(End::First, 55);
    assert_eq!((s.used_part(), s.frame()), ((40, 40), 40));
    s.move_part(End::First, 20);
    s.move_part(End::Second, 3);
    assert_eq!((s.used_part(), s.frame()), ((20, 20), 20));
}

/// It is never refused, so the other end makes room.
#[test]
fn an_end_can_be_put_at_any_frame() {
    let mut s = trimmed(20, 40);
    s.show(50);
    s.start_here();
    assert_eq!((s.used_part(), s.frame()), ((50, LAST), 50));
    s.show(10);
    s.end_here();
    assert_eq!(s.used_part(), (0, 10));
    s.undo();
    assert_eq!(s.used_part(), (50, LAST));
    s.undo();
    assert_eq!(s.used_part(), (20, 40));
}

#[test]
fn every_third_frame_stays_the_same_frames() {
    let mut opened = crate::model::testing::opened();
    opened.project.range = Some(ClipRange {
        start: 7,
        end: LAST,
        step: NonZeroUsize::new(3).unwrap(),
    });
    let mut s = Session::new(opened);
    for frame in (1..FRAMES).step_by(3) {
        s.edit("points", |p| p.put(0, frame, tracked(frame, 1, 0)));
    }
    s.move_part(End::First, 15);
    assert_eq!((s.used_part(), used(&s)[0]), ((13, LAST), 13));
    s.step_part(End::First, -1);
    assert_eq!(used(&s)[..2], [10, 13]);
    s.use_whole_clip();
    assert_eq!((s.used_part(), s.is_trimmed()), ((1, LAST), false));
    assert_eq!(used(&s).len(), 20);
}

#[test]
fn time_counts_from_the_frame_chosen_until_that_is_taken_back() {
    let mut s = finished();
    s.set_curve(Some(Model::Line));
    let slope = parameter(&s, 1).value;
    s.show(30);
    s.time_zero_here();
    assert_eq!(
        (s.clock(30), s.clock(0)),
        ("0.000 s".into(), "−0.500 s".into())
    );
    assert_eq!(s.longest_clock(), "−0.983 s");
    assert_eq!(s.time_zero_frame(), Some(30));
    for (row, dot) in s.analysis().rows.iter().zip(s.graph().dots) {
        assert_eq!(
            (row.state.time, dot.time),
            (s.time(row.frame), s.time(dot.frame))
        );
    }
    assert!((parameter(&s, 1).value - slope).abs() < 1e-9);
    // Height still counts from the first point.
    assert_eq!(s.project().zero().place, place(0));
    // It stays when the ends move.
    s.move_part(End::First, 10);
    assert_eq!(s.clock(30), "0.000 s");
    s.time_zero_at_first_point();
    assert_eq!((s.clock(10), s.time_zero_frame()), ("0.000 s".into(), None));
    s.undo();
    s.undo();
    s.undo();
    assert_eq!(
        (s.clock(0), s.has_own_time_zero()),
        ("0.000 s".into(), false)
    );
}

#[test]
fn following_keeps_to_the_part_used() {
    let mut s = session();
    s.skip_length();
    s.move_part(End::First, 10);
    s.move_part(End::Second, 40);
    // Outside it nothing is looked for. A click, or a circle drawn, brings up the nearest
    // frame that is used, for another one.
    s.show(5);
    s.look_at(5, place(5));
    assert!(!s.wants_look());
    s.click(5, place(5));
    assert_eq!((s.frame(), s.is_looking()), (10, false));
    s.show(50);
    s.track(50, circle(place(50)));
    assert_eq!((s.frame(), s.is_following()), (40, false));
    assert!(s.take_jobs().is_empty());
    s.show(10);
    s.track(10, circle(place(10)));
    assert_eq!(following(&mut s), (10, 40));
    // The ends stay where they are meanwhile.
    s.move_part(End::First, 0);
    s.start_here();
    s.use_whole_clip();
    s.time_zero_here();
    assert_eq!((s.used_part(), s.has_own_time_zero()), ((10, 40), false));
}

#[test]
fn following_the_whole_clip_goes_to_its_end() {
    let mut s = session();
    s.skip_length();
    s.track(0, circle(place(0)));
    assert_eq!(following(&mut s), (0, LAST));
}

#[test]
fn points_outside_the_part_outlast_new_tracking() {
    let mut s = trimmed(10, 40);
    s.show(5);
    s.went_wrong_here();
    assert_eq!((s.frame(), frames(&s).len()), (10, FRAMES));
    s.show(30);
    s.went_wrong_here();
    let left: Vec<usize> = (0..30).chain(41..FRAMES).collect();
    assert_eq!(frames(&s), left);
    s.use_whole_clip();
    assert_eq!(used(&s), left);
}

#[test]
fn a_new_size_is_followed_from_the_start_of_the_part() {
    let mut s = trimmed(10, 40);
    s.show(20);
    s.resize(18.0);
    s.use_size();
    assert_eq!(following(&mut s), (10, 40));
    let mut s = trimmed(10, 40);
    s.show(5);
    assert!(s.outline().is_none());
}

#[test]
fn trouble_outside_the_part_needs_no_answer() {
    let mut s = lost();
    assert!(s.has_stopped());
    s.show(19);
    s.end_here();
    assert_eq!((s.trouble(), s.aim()), (None, Aim::Nothing));
    assert!(!s.warnings().iter().any(|w| w.contains(LOST)));
    s.undo();
    assert!(s.trouble().is_some() && s.has_stopped());
}

#[test]
fn playing_keeps_to_the_part_used() {
    let mut s = trimmed(10, 40);
    for from in [0, 40, 50] {
        s.show(from);
        s.play();
        assert_eq!(s.frame(), 10, "from {from}");
    }
    for _ in 0..30 {
        s.tick(0.05, true);
        assert!(s.is_in_part(s.frame()));
    }
    assert_eq!((s.frame(), s.is_playing()), (40, false));
    s.show(20);
    s.play();
    assert_eq!(s.frame(), 20);
    s.move_part(End::Second, 30);
    assert!(!s.is_playing());
}

#[test]
fn what_is_shown_first_and_last_is_in_the_part() {
    let mut s = trimmed(10, 40);
    s.finish();
    assert_eq!(s.frame(), 40);
    s.go_to(Step::Object);
    assert_eq!(s.frame(), 10);
    let opened = Opened {
        project: s.project().clone(),
        ..crate::model::testing::opened()
    };
    assert_eq!(Session::new(opened).frame(), 10);
}

#[test]
fn leaving_out_every_point_says_how_to_get_them_back() {
    let mut s = session();
    s.skip_length();
    follow(&mut s, 0, 20);
    s.follow_ended();
    s.caught_up();
    assert!(!s.too_few_points().contains("tape"));
    s.move_part(End::First, 30);
    assert!(used(&s).is_empty());
    assert!(s.too_few_points().contains("Move an end on the tape"));
}

#[test]
fn few_points_are_not_said_to_be_left_out_when_all_are_used() {
    let mut s = session();
    s.skip_length();
    s.use_tool(Some(Tool::Mark));
    s.click(0, place(0));
    s.click(2, place(2));
    s.move_part(End::Second, 40);
    assert_eq!((s.points_used(), s.is_trimmed()), (2, true));
    assert!(!s.too_few_points().contains("left out"));
    s.move_part(End::First, 2);
    assert_eq!(s.points_used(), 1);
    assert!(!s.too_few_points().contains("Most"));
    s.move_part(End::First, 3);
    assert!(s.too_few_points().contains("Most"));
}

#[test]
fn a_fitted_stretch_outside_the_part_waits_until_it_is_back() {
    let mut s = finished();
    s.set_curve(Some(Model::Line));
    s.set_stretch(Some((0.0, 0.3)));
    let (stretch, slope) = (s.fitted_stretch(), parameter(&s, 1));
    s.move_part(End::First, 30);
    let dots = s.graph().dots;
    let ends = (dots[0].time, dots.last().unwrap().time);
    assert_eq!(s.fitted_stretch(), Some(ends));
    assert!(matches!(s.fit(), Some((_, Ok(_)))));
    s.use_whole_clip();
    assert_eq!((s.fitted_stretch(), parameter(&s, 1)), (stretch, slope));
}

#[test]
fn the_end_stays_at_or_after_the_first_frame_that_can_be_used() {
    let mut opened = crate::model::testing::opened();
    opened.project.range = Some(ClipRange {
        start: 1,
        end: LAST,
        step: NonZeroUsize::new(3).unwrap(),
    });
    let mut s = Session::new(opened);
    s.show(0);
    s.end_here();
    assert_eq!(s.used_part(), (1, 1));
}

#[test]
fn a_click_that_waits_is_forgotten_when_an_end_shows_another_frame() {
    let mut s = session();
    s.skip_length();
    s.show(10);
    s.click(10, place(10));
    assert!(s.is_looking());
    s.move_part(End::First, 10);
    assert!(s.is_looking());
    s.move_part(End::First, 12);
    assert!(!s.is_looking());
}

fn others(s: &Session) -> Vec<usize> {
    let all = s.other_dots();
    all[0].1.iter().map(|dot| dot.frame).collect()
}

#[test]
fn the_part_and_time_zero_hold_for_every_object() {
    // The first has points in every frame, and the second in the first ten.
    let mut s = two();
    s.move_part(End::First, 4);
    s.move_part(End::Second, 40);
    assert_eq!(
        (used(&s), others(&s)),
        (Vec::from_iter(4..10), Vec::from_iter(4..=40))
    );
    assert_eq!((s.points_used(), s.clock(4)), (6, "0.000 s".into()));
    s.show(8);
    s.time_zero_here();
    let zero = |dots: &[crate::model::Dot]| dots.iter().find(|dot| dot.time == 0.0).unwrap().frame;
    assert_eq!((zero(&s.graph().dots), zero(&s.other_dots()[0].1)), (8, 8));
    s.use_whole_clip();
    assert_eq!((used(&s).len(), others(&s).len()), (10, FRAMES));
}

#[test]
fn what_is_said_about_left_out_points_is_about_the_object_chosen() {
    let mut s = two();
    let told = |s: &Session| {
        let mut all = s.warnings().into_iter();
        all.any(|w| w.starts_with("Object B: Most of the points are left out"))
    };
    s.move_part(End::First, 8);
    assert_eq!((s.points_used(), told(&s)), (2, false));
    s.move_part(End::First, 9);
    assert_eq!((s.points_used(), told(&s)), (1, true));
    s.settle();
    s.choose_object(0);
    assert_eq!((s.points_used(), told(&s)), (FRAMES - 9, false));
    assert!(!s.too_few_points().contains("left out"));
}

#[test]
fn time_zero_goes_back_to_the_first_object_with_points_in_the_part() {
    let mut s = two();
    s.choose_object(1);
    s.move_part(End::First, 5);
    s.settle();
    s.show(20);
    s.time_zero_here();
    assert_eq!(s.clock(20), "0.000 s");
    s.time_zero_at_first_point();
    assert_eq!(s.clock(5), "0.000 s");
    // Now the first object has none there.
    s.remove_object(0);
    s.add_object();
    s.use_tool(Some(Tool::Mark));
    s.click(20, place(20));
    s.move_part(End::First, 15);
    s.settle();
    s.show(30);
    s.time_zero_here();
    s.time_zero_at_first_point();
    assert_eq!(s.clock(20), "0.000 s");
}

#[test]
fn another_object_starts_where_the_part_does() {
    let mut s = two();
    s.move_part(End::First, 12);
    s.move_part(End::Second, 40);
    s.settle();
    s.add_object();
    assert_eq!((s.frame(), s.is_in_part(s.frame())), (12, true));
    s.track(12, circle(place(12)));
    assert_eq!(following(&mut s), (12, 40));
}
