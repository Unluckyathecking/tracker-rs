use super::*;
use tracker_core::project::Mark;

#[test]
fn losing_the_object_shows_where_and_one_click_carries_on() {
    let mut s = lost();
    let trouble = s.trouble().unwrap();
    assert_eq!((trouble.frame, trouble.why), (20, Miss::Unlike));
    assert_eq!((s.frame(), s.aim()), (20, Aim::Object(Tool::Follow)));
    // The strip above says so until the user has gone on.
    let says_lost = |s: &Session| {
        s.warnings()
            .iter()
            .any(|w| w.contains("not found in the last"))
    };
    assert!(!says_lost(&s));
    let mut finished = lost();
    finished.finish();
    finished.caught_up();
    assert!(says_lost(&finished));
    let run = follow(&mut s, 25, FRAMES);
    s.follow_ended();
    assert!(s.trouble().is_none());
    assert_eq!(frames(&s).len(), FRAMES - 5);
    // A run of its own, as its click has an error of its own.
    assert_eq!(run, 1);
}

#[test]
fn a_miss_that_was_made_good_is_not_trouble() {
    let mut s = session();
    s.skip_length();
    let run = follow(&mut s, 0, 5);
    missed(&mut s, 5, Miss::Vague);
    for frame in 6..10 {
        s.follow_step(&step(frame, Ok(tracked(frame, 0, run))));
    }
    s.follow_ended();
    assert!(s.trouble().is_none());
    assert_eq!(frames(&s).len(), 9);
}

#[test]
fn a_whole_run_is_undone_at_once_and_redone() {
    let mut s = finished();
    s.undo();
    assert!(frames(&s).is_empty());
    assert_eq!(s.step(), Step::Object);
    s.redo();
    assert_eq!((frames(&s).len(), s.step()), (FRAMES, Step::Graph));
    s.undo();
    s.undo();
    assert_eq!((s.step(), s.can_undo()), (Step::Length, None));
}

#[test]
fn undoing_during_a_run_stops_it() {
    let mut s = session();
    set_length(&mut s, "1");
    let run = follow(&mut s, 0, 10);
    s.undo();
    assert_eq!(s.take_jobs(), [Job::StopFollowing]);
    s.follow_step(&step(10, Ok(tracked(10, 0, run))));
    assert!(frames(&s).is_empty());
}

#[test]
fn a_new_click_clears_old_tracking_ahead_but_nothing_put_by_hand() {
    let mut s = finished();
    s.use_tool(Some(Tool::Mark));
    s.click(50, place(50));
    s.use_tool(Some(Tool::Follow));
    let run = follow(&mut s, 30, 40);
    for frame in 40..50 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    let expected: Vec<usize> = (0..40).chain([50]).collect();
    assert_eq!(frames(&s), expected);
    let runs = |f: usize| s.object().marks[&f].run;
    assert_eq!((runs(29), runs(30), runs(50)), (Some(0), Some(run), None));
}

#[test]
fn points_from_where_it_went_wrong_can_be_taken_away() {
    let mut s = finished();
    s.show(35);
    s.went_wrong_here();
    assert_eq!(frames(&s), (0..35).collect::<Vec<_>>());
    assert_eq!((s.frame(), s.aim()), (35, Aim::Object(Tool::Follow)));
    s.undo();
    assert_eq!(frames(&s).len(), FRAMES);
    s.show(0);
    s.went_wrong_here();
    assert_eq!((frames(&s).len(), s.step()), (0, Step::Object));
}

#[test]
fn a_new_size_is_followed_again_from_the_click() {
    let mut s = finished();
    s.show(7);
    let (centre, radius) = s.outline().unwrap();
    assert_eq!((centre, radius), (place(7), 12.0));
    s.resize(15.0);
    s.resize(18.0);
    assert_eq!(s.outline().unwrap().1, 18.0);
    assert!(s.take_jobs().is_empty());
    s.use_size();
    assert_eq!(s.frame(), 0);
    let jobs = s.take_jobs();
    let centre = place(0);
    let circle = Circle::Drawn {
        centre,
        radius: 18.0,
    };
    let follow = Job::Follow {
        start: 0,
        end: FRAMES - 1,
        circle,
        run: 1,
    };
    assert_eq!(jobs, [follow]);
    s.follow_step(&step(0, Ok(tracked(0, 0, 1))));
    s.follow_ended();
    s.undo();
    assert_eq!(frames(&s).len(), FRAMES);
}

#[test]
fn a_place_put_by_hand_has_no_outline_to_resize() {
    let mut s = session();
    s.skip_length();
    s.use_tool(Some(Tool::Mark));
    s.click(3, place(3));
    s.show(3);
    s.resize(30.0);
    s.use_size();
    assert!(s.outline().is_none() && s.take_jobs().is_empty());
}

#[test]
fn stopping_after_a_miss_still_says_why() {
    let mut s = session();
    s.skip_length();
    follow(&mut s, 0, 10);
    missed(&mut s, 10, Miss::Edge);
    missed(&mut s, 11, Miss::Edge);
    s.stop();
    let trouble = s.trouble().unwrap();
    assert_eq!((trouble.frame, trouble.why), (10, Miss::Edge));
    assert_eq!((s.frame(), s.aim()), (10, Aim::Object(Tool::Follow)));
}

#[test]
fn undo_before_anything_was_found_only_stops_the_run() {
    let mut s = session();
    set_length(&mut s, "1");
    s.track(0, circle(place(0)));
    started(&mut s);
    assert!(s.can_undo().is_some());
    s.undo();
    assert_eq!(s.take_jobs(), [Job::StopFollowing]);
    assert!(s.is_done(Step::Length));
    assert_eq!(s.aim(), Aim::Object(Tool::Follow));
}

#[test]
fn redo_with_nothing_to_redo_stops_nothing() {
    let mut s = session();
    s.skip_length();
    follow(&mut s, 0, 10);
    s.redo();
    assert!(s.is_following() && !s.take_jobs().contains(&Job::StopFollowing));
}

/// Click in frame `start` and find the object only up to `end`.
fn follow_and_lose(s: &mut Session, start: usize, end: usize) {
    follow(s, start, end);
    for frame in end..(end + 10).min(FRAMES) {
        missed(s, frame, Miss::Unlike);
    }
    s.follow_ended();
}

#[test]
fn a_click_that_adds_no_more_points_is_known() {
    let mut s = lost();
    assert!(!s.is_stuck());
    follow_and_lose(&mut s, 20, 22);
    assert!(!s.is_stuck(), "one more was found");
    // Nothing after the click, so that is not kept either. See `asking.rs`.
    follow_and_lose(&mut s, 22, 23);
    assert!(s.was_lost_at_once() && !s.is_stuck());
    assert_eq!((s.frame(), frames(&s).len()), (22, 22));

    // The same places again are nothing new.
    let stuck = || {
        let mut s = lost();
        follow_and_lose(&mut s, 10, 20);
        assert!(s.is_stuck());
        s
    };
    let mut s = stuck();
    s.undo();
    assert!(!s.is_stuck());

    let mut s = stuck();
    s.use_tool(Some(Tool::Mark));
    assert!(!s.is_stuck());
    s.click(20, place(20));
    s.use_tool(Some(Tool::Follow));
    assert!(!s.is_stuck(), "that was an earlier click");
}

#[test]
fn a_click_in_the_last_frame_is_not_a_failure() {
    let mut s = lost();
    follow_and_lose(&mut s, FRAMES - 1, FRAMES);
    assert!(s.trouble().is_none() && !s.is_stuck());
}

#[test]
fn a_run_that_the_user_stops_is_not_a_failure() {
    let mut s = lost();
    s.show(25);
    s.track(25, circle(place(25)));
    started(&mut s);
    s.stop();
    assert!(!s.is_stuck());
}

/// The strip has the words of the tool then.
#[test]
fn with_a_tool_in_hand_the_notes_say_that_the_object_was_lost() {
    let mut s = lost();
    let told = |s: &Session| s.warnings().iter().any(|w| w.starts_with(LOST));
    assert!(s.has_stopped() && !told(&s));
    s.pick_up("lamp");
    assert!(told(&s));
    s.put_away();
    assert!(!told(&s));
}

/// Follow from the first frame with this many pixels from one frame to the next. The radius
/// is 12.
fn follow_at(s: &mut Session, step_length: f64, end: usize) {
    s.track(0, circle(place(0)));
    let run = started(s);
    for frame in 0..end {
        let mark = Mark {
            pixel: place(0) + Point::new(step_length * frame as f64, 0.0),
            ..tracked(frame, 0, run)
        };
        s.follow_step(&step(frame, Ok(mark)));
    }
}

#[test]
fn what_helps_against_a_blur_is_told_only_where_a_fast_object_was_lost() {
    for (length, is_fast) in [(23.0, false), (25.0, true)] {
        let mut s = session();
        set_length(&mut s, "1");
        follow_at(&mut s, length, 20);
        assert_eq!(s.if_blurred(), None, "it is still being followed");
        for frame in 20..30 {
            missed(&mut s, frame, Miss::Unlike);
        }
        s.follow_ended();
        assert_eq!(s.if_blurred().is_some(), is_fast, "{length}");
        s.finish();
        assert_eq!(s.if_blurred(), None);

        let mut s = session();
        set_length(&mut s, "1");
        follow_at(&mut s, length, FRAMES);
        s.follow_ended();
        assert_eq!(s.if_blurred(), None, "it was followed to the end");
    }
}

/// However late it was lost, the reason and what helps are about the same frame.
#[test]
fn what_helps_against_a_blur_goes_by_the_reason_that_is_told() {
    for misses in [1, 9, 10] {
        for (first, later) in [(Miss::Unlike, Miss::Edge), (Miss::Edge, Miss::Unlike)] {
            let mut s = session();
            set_length(&mut s, "1");
            follow_at(&mut s, 25.0, 20);
            missed(&mut s, 20, first);
            for frame in 21..20 + misses {
                missed(&mut s, frame, later);
            }
            s.follow_ended();
            let told = s.trouble().map(|trouble| (trouble.frame, trouble.why));
            assert_eq!(told, Some((20, first)), "{misses}");
            assert_eq!(s.if_blurred().is_some(), first == Miss::Unlike, "{misses}");
        }
    }
}

#[test]
fn what_helps_against_a_blur_is_told_after_a_click_that_leads_nowhere() {
    for (why, is_told) in [
        (Miss::Unlike, true),
        (Miss::Vague, true),
        (Miss::Edge, false),
        (Miss::Tied, false),
        (Miss::Ambiguous, false),
    ] {
        let mut s = session();
        set_length(&mut s, "1");
        follow(&mut s, 10, 11);
        missed(&mut s, 11, why);
        // Only the first miss is about the click.
        missed(&mut s, 12, Miss::Edge);
        s.follow_ended();
        assert!(s.was_lost_at_once());
        assert_eq!(s.if_blurred().is_some(), is_told, "{why:?}");
        s.use_tool(Some(Tool::Follow));
        assert_eq!(s.if_blurred(), None, "the question is gone");
    }
}
