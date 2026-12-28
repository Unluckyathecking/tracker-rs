//! Playing slower or over and over, going to a frame, and going on by more than one.

use super::objects::two;
use super::*;
use crate::model::testing::opened;
use std::num::NonZeroUsize;
use tracker_core::project::ClipRange;

const LAST: usize = FRAMES - 1;

fn used(s: &Session) -> Vec<usize> {
    s.graph().dots.iter().map(|dot| dot.frame).collect()
}

/// Every nth frame from this one on.
fn every(first: usize, step: usize) -> Vec<usize> {
    (first..FRAMES).step_by(step).collect()
}

fn with_range(start: usize, end: usize, step: usize) -> Session {
    let mut opened = opened();
    let step = NonZeroUsize::new(step).unwrap();
    opened.project.range = Some(ClipRange { start, end, step });
    let mut s = Session::new(opened);
    s.skip_length();
    s
}

fn play_for(s: &mut Session, ticks: usize) -> Vec<usize> {
    let mut seen = vec![s.frame()];
    for _ in 0..ticks {
        s.tick(1.0 / 240.0, true);
        seen.push(s.frame());
    }
    seen
}

#[test]
fn the_pace_says_how_soon_the_next_frame_comes() {
    for (times, frame) in [(0.1, 2), (0.25, 5), (0.5, 10), (1.0, 20), (2.0, 40)] {
        let mut s = finished();
        s.set_pace(Pace {
            times,
            ..Pace::default()
        });
        s.show(0);
        s.play();
        for _ in 0..200 {
            s.tick(20.1 / 60.0 / 200.0, true);
        }
        assert_eq!(s.frame(), frame, "{times}");
        // A picture that is late is waited for.
        s.tick(0.05, false);
        assert_eq!(s.frame(), frame);
    }
}

/// How fast it plays is no "filmed at".
#[test]
fn playing_changes_no_number_and_is_no_change_to_save() {
    let mut s = finished();
    s.set_filmed_at(Some(240.0));
    s.set_curve(Some(Model::Parabola));
    s.settle();
    let version = s.version(0);
    s.was_saved("a.motion".into(), version);
    let numbers = |s: &Session| (s.analysis().clone(), s.clock(30), parameter(s, 2));
    let (before, project) = (numbers(&s), s.project().clone());
    for times in [0.1, 0.25, 0.5, 2.0] {
        s.set_pace(Pace {
            times,
            is_over_and_over: true,
        });
        s.show(0);
        s.play();
        play_for(&mut s, 100);
        s.pause();
        assert_eq!((numbers(&s), s.project()), (before.clone(), &project));
        assert!(!s.is_unsaved());
    }
}

#[test]
fn the_part_used_plays_over_and_over() {
    let mut s = finished();
    s.move_part(End::First, 10);
    s.move_part(End::Second, 13);
    s.settle();
    s.set_pace(Pace {
        is_over_and_over: true,
        ..Pace::default()
    });
    s.play();
    // The last frame is there as long as the others.
    let mut seen = play_for(&mut s, 160);
    assert!(s.is_playing());
    let count = |frame| seen.iter().filter(|seen| **seen == frame).count();
    assert!(count(13).abs_diff(count(11)) <= 6, "{seen:?}");
    seen.dedup();
    assert!(seen.starts_with(&[10, 11, 12, 13, 10, 11]), "{seen:?}");
    // One that is not wanted any more ends as always.
    s.set_pace(Pace::default());
    play_for(&mut s, 40);
    assert_eq!((s.frame(), s.is_playing()), (13, false));
}

#[test]
fn a_part_of_one_frame_does_not_play_for_ever() {
    let mut s = finished();
    s.move_part(End::First, 20);
    s.move_part(End::Second, 20);
    s.settle();
    s.set_pace(Pace {
        is_over_and_over: true,
        ..Pace::default()
    });
    s.play();
    s.tick(0.05, true);
    assert_eq!((s.frame(), s.is_playing()), (20, false));
}

#[test]
fn only_points_a_step_apart_count_and_all_come_back() {
    let mut s = finished();
    let (before, all) = (s.project().clone(), s.analysis().clone());
    s.set_step_size(5);
    s.settle();
    assert_eq!((used(&s), s.step_size()), (every(0, 5), 5));
    // The others are still there.
    assert_eq!(frames(&s).len(), FRAMES);
    let time = s.analysis().rows[2].state.time;
    assert!((time - 10.0 / 60.0).abs() < 1e-9);
    assert!(!s.is_trimmed());
    s.undo();
    assert_eq!((s.project(), s.analysis()), (&before, &all));
    s.redo();
    assert_eq!(used(&s), every(0, 5));
    s.set_step_size(1);
    s.settle();
    assert_eq!((s.project(), s.analysis()), (&before, &all));
}

#[test]
fn the_first_point_counts_with_every_step_size() {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 10, FRAMES);
    s.follow_ended();
    s.caught_up();
    let before = s.project().clone();
    // One change, as while a number is dragged.
    for step in [2, 3, 4, 7, 4] {
        s.set_step_size(step);
        assert_eq!(used(&s), every(10, step), "{step}");
        assert_eq!((s.clock(10), s.is_trimmed()), ("0.000 s".into(), false));
    }
    s.settle();
    s.undo();
    assert_eq!(s.project(), &before);
    s.redo();
    s.set_step_size(1);
    assert_eq!(s.project(), &before);
}

#[test]
fn the_ends_that_the_user_set_stay_with_a_step_size() {
    let mut s = finished();
    s.move_part(End::First, 12);
    s.move_part(End::Second, 41);
    s.settle();
    s.set_step_size(5);
    s.settle();
    assert_eq!(used(&s), [12, 17, 22, 27, 32, 37]);
    s.show_end(End::Second);
    assert_eq!(s.frame(), 37);
    s.show_end(End::First);
    assert_eq!(s.frame(), 12);
    s.set_step_size(1);
    assert_eq!(s.used_part(), (12, 41));
}

#[test]
fn the_first_point_of_any_object_counts() {
    let mut s = two();
    s.set_step_size(4);
    assert!(s.uses(0));
    assert_eq!(used(&s), [0, 4, 8]);
}

#[test]
fn a_step_goes_from_one_frame_that_counts_to_the_next() {
    let mut s = with_range(3, 40, 5);
    let mut go = |from, steps| {
        s.show(from);
        s.step_by(steps);
        s.frame()
    };
    assert_eq!((go(3, 1), go(8, -1), go(8, 10)), (8, 3, 58));
    // From between two of them.
    assert_eq!((go(10, 1), go(10, -1), go(1, 1), go(1, -1)), (13, 8, 3, 3));
    // Beyond the part, and no further than the clip.
    assert_eq!(
        (go(38, 1), go(58, 1), go(59, 1), go(3, -1)),
        (43, 58, 58, 3)
    );
    assert_eq!((go(20, isize::MIN), go(20, isize::MAX)), (3, 58));
    assert_eq!(
        (s.on_a_step(0), s.on_a_step(10), s.on_a_step(11)),
        (3, 8, 13)
    );
    assert_eq!(s.on_a_step(usize::MAX), 58);
}

/// Nothing checks how long a step in a file is.
#[test]
fn a_step_longer_than_the_clip_does_no_harm() {
    for step in [LAST, FRAMES, 1 << 40, isize::MAX as usize, usize::MAX] {
        let mut s = with_range(3, 40, step);
        s.step_by(1);
        s.step_by(-1);
        s.show_near(30);
        s.show_end(End::Second);
        assert_eq!(s.frame(), 3, "{step}");
        s.step_part(End::First, 1);
        assert_eq!(s.used_part(), (3, 40));
        s.use_tool(Some(Tool::Mark));
        s.click(3, place(3));
        assert_eq!((frames(&s), s.aim()), (vec![3], Aim::Nothing));
        s.set_frames_a_click(7);
        assert!(s.frames_a_click() >= LAST);
        s.set_step_size(2);
        s.settle();
        assert_eq!((s.step_size(), s.uses(3), s.uses(5)), (2, true, true));
    }
}

#[test]
fn a_marking_click_goes_on_by_the_step_size() {
    let mut s = session();
    s.skip_length();
    s.use_tool(Some(Tool::Mark));
    assert_eq!(s.frames_a_click(), 2);
    s.set_step_size(7);
    s.settle();
    for frame in [0, 7, 14] {
        assert_eq!(s.frame(), frame);
        s.click(frame, place(frame));
    }
    assert_eq!((s.frames_a_click(), used(&s)), (7, vec![0, 7, 14]));
    s.set_frames_a_click(20);
    assert_eq!((s.frames_a_click(), s.every()), (21, 3));
    s.click(21, place(21));
    assert_eq!(s.frame(), 42);
    // Undoing takes the clicks back one by one, and then the step size.
    for _ in 0..4 {
        s.undo();
    }
    assert!(frames(&s).is_empty() && s.step_size() == 7);
    s.undo();
    assert_eq!(s.step_size(), 1);
}

#[test]
fn following_with_a_step_size_begins_with_the_frame_clicked() {
    let mut s = session();
    set_length(&mut s, "1");
    s.set_step_size(6);
    s.settle();
    follow(&mut s, 12, FRAMES);
    s.follow_ended();
    s.caught_up();
    assert_eq!((used(&s), frames(&s).len()), (every(12, 6), FRAMES - 12));
}

#[test]
fn nothing_changes_the_step_size_while_something_is_followed() {
    let mut s = session();
    s.skip_length();
    follow(&mut s, 0, 10);
    s.set_step_size(3);
    assert_eq!(s.step_size(), 1);
}

#[test]
fn too_long_a_step_says_how_to_get_the_points_back() {
    let mut s = session();
    s.skip_length();
    follow(&mut s, 0, 20);
    s.follow_ended();
    s.caught_up();
    s.set_step_size(30);
    assert!(s.too_few_points().contains("Make the step size smaller"));
}

#[test]
fn a_frame_that_is_typed_is_shown_or_refused() {
    let mut s = finished();
    s.set_step_size(5);
    for (text, frame) in [("17", 17), (" 0 ", 0), ("59", 59), ("007", 7)] {
        assert_eq!((s.go_to_frame(text), s.frame()), (Ok(()), frame));
    }
    s.play();
    for text in [
        "",
        "60",
        "-1",
        "1.5",
        "1 2",
        "x",
        "99999999999999999999999",
        "NaN",
    ] {
        let why = s.go_to_frame(text).unwrap_err();
        assert_eq!(why, "Type a whole number from 0 to 59.");
    }
    assert_eq!((s.frame(), s.is_playing()), (7, true));
}

#[test]
fn a_time_that_is_typed_is_the_one_on_the_graph() {
    let mut opened = opened();
    // Uneven, as phones film.
    let times = (0..FRAMES).map(|n| n as f64 / 60.0 + 0.004 * (n % 3) as f64);
    opened.clip.times = times.collect();
    let mut s = Session::new(opened);
    s.set_filmed_at(Some(240.0));
    s.show(20);
    s.time_zero_here();
    for frame in 0..FRAMES {
        let clock = s.clock(frame);
        s.show(if frame == 0 { 1 } else { 0 });
        for text in [clock.clone(), clock.replace(" s", "").replace('.', ",")] {
            assert_eq!((s.go_to_time(&text), s.frame()), (Ok(()), frame), "{text}");
        }
    }
    for text in [
        "", "s", "1000", "-1000", "inf", "nan", "NaN s", "1e-3", "0.1.2", "1,2,3",
    ] {
        let why = s.go_to_time(text).unwrap_err();
        let range = format!("Type a time from {} to {}.", s.clock(0), s.clock(LAST));
        assert_eq!((why, s.frame()), (range, LAST), "{text}");
    }
}

#[test]
fn a_time_that_could_be_two_numbers_is_refused() {
    let mut opened = opened();
    opened.clip.times = (0..FRAMES).map(|n| n as f64 * 100.0).collect();
    let mut s = Session::new(opened);
    assert!(s.go_to_time("1,234").unwrap_err().contains("two numbers"));
    assert_eq!((s.go_to_time("1.234"), s.frame()), (Ok(()), 0));
    assert_eq!((s.go_to_time("1234"), s.frame()), (Ok(()), 12));
    assert_eq!((s.go_to_time("1234,5"), s.frame()), (Ok(()), 12));
}

/// Five frames a step, and nothing marked yet.
fn by_fives() -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    s.set_step_size(5);
    s.settle();
    s
}

#[test]
fn the_steps_begin_at_the_frame_that_was_clicked_first() {
    let mut s = by_fives();
    let before = s.project().clone();
    follow(&mut s, 7, FRAMES);
    s.follow_ended();
    s.caught_up();
    assert_eq!(used(&s), every(7, 5));
    assert_eq!(s.project().zero().time, s.clip.time(7));
    assert_eq!(s.project().zero().place, s.object().marks[&7].pixel);
    s.undo();
    assert_eq!(s.project(), &before);

    // By hand too, without going to another frame first.
    s.show(7);
    s.use_tool(Some(Tool::Mark));
    assert_eq!(s.frame(), 7);
    s.click(7, place(7));
    assert_eq!((s.frame(), used(&s)), (12, vec![7]));
    s.click(12, place(12));
    s.click(17, place(17));
    assert_eq!(used(&s), [7, 12, 17]);
    // Now they stay where they are.
    s.show(14);
    s.click(14, place(14));
    assert_eq!((s.frame(), used(&s)), (12, vec![7, 12, 17]));
    for _ in 0..3 {
        s.undo();
    }
    assert_eq!(s.project(), &before);
}

#[test]
fn an_end_that_the_user_set_stays_before_the_first_click() {
    let mut s = with_range(20, 45, 5);
    s.show(33);
    s.use_tool(Some(Tool::Mark));
    s.click(33, place(33));
    assert_eq!((s.used_part(), used(&s)), ((23, 45), vec![33]));
    // Outside of it a click only leads back.
    let mut s = with_range(20, 45, 5);
    s.show(7);
    s.use_tool(Some(Tool::Mark));
    s.click(7, place(7));
    assert_eq!((s.used_part(), s.object().marks.len()), ((20, 45), 0));
}

#[test]
fn an_object_lost_at_once_leaves_the_steps_as_they_were() {
    let mut s = by_fives();
    let before = s.project().range;
    follow(&mut s, 7, 8);
    assert_ne!(s.project().range, before);
    for frame in 8..18 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    s.caught_up();
    assert_eq!((s.object().marks.len(), s.project().range), (0, before));
}

#[test]
fn another_object_keeps_to_the_steps_there_are() {
    let mut s = two();
    s.set_step_size(5);
    s.settle();
    let before = s.project().range;
    s.add_object();
    follow(&mut s, 13, FRAMES);
    s.follow_ended();
    s.caught_up();
    assert_eq!(s.project().range, before);
}

#[test]
fn going_back_and_nudging_pass_over_points_that_do_not_count() {
    let mut s = finished();
    s.set_step_size(5);
    s.settle();
    s.show(10);
    s.use_tool(Some(Tool::Mark));
    s.click(10, place(10));
    assert_eq!(s.frame(), 15);
    s.back();
    assert_eq!(s.frame(), 10);

    let mut s = finished();
    s.remove_point();
    s.set_step_size(5);
    s.settle();
    s.show(15);
    s.remove_point();
    let before = s.object().marks.clone();
    s.nudge(Point::new(1.0, 0.0));
    assert_eq!(s.frame(), 10);
    let after = &s.object().marks;
    let moved = before.keys().filter(|n| before[n].pixel != after[n].pixel);
    assert_eq!(moved.collect::<Vec<_>>(), [&10]);
}

#[test]
fn going_back_without_a_point_goes_a_whole_step() {
    let mut s = by_fives();
    s.show(15);
    s.use_tool(Some(Tool::Mark));
    s.back();
    assert_eq!(s.frame(), 10);
}

/// The window sleeps until the next frame is due, which can be longer than the pause that
/// is taken for one of the whole program.
#[test]
fn a_long_wait_for_the_next_frame_is_played_in_full() {
    let mut s = finished();
    s.set_pace(Pace {
        times: 0.1,
        is_over_and_over: false,
    });
    assert_eq!(s.next_due(), None);
    s.show(0);
    s.play();
    for frame in 1..5 {
        let due = s.next_due().unwrap();
        assert!((0.15..0.18).contains(&due), "{due}");
        s.tick(due + 1e-9, true);
        assert_eq!(s.frame(), frame);
    }
    assert!(!s.is_late());
    // After a pause of the whole program it does not leap ahead.
    s.tick(100.0, true);
    assert_eq!(s.frame(), 5);
}

#[test]
fn it_is_late_only_while_pictures_are_waited_for() {
    let mut s = finished();
    s.set_pace(Pace {
        is_over_and_over: true,
        ..Pace::default()
    });
    s.show(0);
    s.play();
    for k in 0..200 {
        s.tick(0.01, k % 2 == 0);
    }
    assert!(s.is_late());
    // It can still be read after a pause, but says nothing of another pace.
    s.pause();
    assert!(s.is_late());
    s.play();
    for _ in 0..200 {
        s.tick(0.01, true);
    }
    assert!(!s.is_late());
}

/// A time without a unit is in the one on show, and one with a unit means what it says.
#[test]
fn a_time_is_gone_to_in_the_unit_that_was_chosen() {
    use tracker_core::notation::{Notation, Time, Units, within};
    within(Notation::default(), || {
        let mut s = Session::new(opened());
        s.set_filmed_at(Some(240.0));
        for time in [Time::Milliseconds, Time::Minutes] {
            let units = Units {
                time,
                ..Units::default()
            };
            s.set_part(tracker_core::project::UNITS, "units", &units)
                .unwrap();
            for frame in 0..FRAMES {
                let clock = s.clock(frame);
                let bare = clock.replace(time.symbol(), "");
                assert_ne!(bare, clock);
                let seconds = format!("{} s", s.time(frame));
                for text in [&clock, &bare, &seconds] {
                    s.show(if frame == 0 { 1 } else { 0 });
                    assert_eq!((s.go_to_time(text), s.frame()), (Ok(()), frame), "{text}");
                }
            }
            assert!(
                s.go_to_time("9e9")
                    .unwrap_err()
                    .ends_with(&format!(" {}.", time.symbol()))
            );
        }
    });
}
