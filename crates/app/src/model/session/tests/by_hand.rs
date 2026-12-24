use super::*;
use crate::model::testing::opened;
use tracker_core::project::{ClipRange, Mark};

/// Ready to mark by hand from the first frame.
fn by_hand() -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    s.use_tool(Some(Tool::Mark));
    s
}

#[test]
fn each_click_marks_and_moves_on() {
    let mut s = by_hand();
    // At 60 frames a second, every second one is enough.
    for frame in [0, 2, 4, 6] {
        assert_eq!((s.frame(), s.aim()), (frame, Aim::Object(Tool::Mark)));
        s.click(frame, place(frame));
        // The graph has it at once.
        assert_eq!(s.graph().dots.last().unwrap().frame, frame);
    }
    assert_eq!(frames(&s), [0, 2, 4, 6]);
    assert!(s.object().marks.values().all(|m| m.run.is_none()));
    assert_eq!(s.object().marks[&4].time, 4.0 / 60.0);
}

#[test]
fn a_fall_marked_by_hand_gives_g_and_the_fit_follows_each_click() {
    let mut s = by_hand();
    s.set_curve(Some(Model::Parabola));
    let mut clicks = 0;
    while s.aim() == Aim::Object(Tool::Mark) {
        let frame = s.frame();
        s.click(frame, place(frame));
        clicks += 1;
        assert_eq!(s.fit().unwrap().1.is_ok(), clicks >= 4);
    }
    // To the last frame of the clip, and then marking is over.
    assert_eq!((clicks, s.frame()), (30, 58));
    assert!((parameter(&s, 2).value + 9.81).abs() < 1e-6);
    // Even the last click can be taken back and made again.
    s.undo();
    assert_eq!((s.frame(), s.aim()), (58, Aim::Object(Tool::Mark)));
    s.redo();
    assert_eq!((frames(&s).len(), s.aim()), (30, Aim::Nothing));
}

#[test]
fn a_fall_needs_ten_to_twenty_clicks_however_it_was_filmed() {
    for (filmed, plays) in [
        (25.0, 25.0),
        (30.0, 30.0),
        (50.0, 50.0),
        (60.0, 60.0),
        (240.0, 240.0),
        (240.0, 30.0),
        (960.0, 30.0),
    ] {
        let mut opened = opened();
        opened.project.clip.rate = plays;
        opened.project.filmed_at = (filmed != plays).then_some(filmed);
        let s = Session::new(opened);
        // From one metre and from two.
        for height in [1.0, 2.0] {
            let seconds = f64::sqrt(2.0 * height / 9.81);
            let clicks = seconds * filmed / s.every() as f64;
            assert!((10.0..=20.0).contains(&clicks), "{filmed}: {clicks}");
        }
    }
    let mut opened = opened();
    opened.project.clip.rate = 0.0;
    assert_eq!(Session::new(opened).every(), 1);
}

#[test]
fn when_following_stops_the_way_chosen_once_is_kept() {
    let mut s = lost();
    s.use_tool(Some(Tool::Mark));
    assert_eq!((s.frame(), s.aim()), (20, Aim::Object(Tool::Mark)));
    s.click(20, place(20));
    assert!(s.trouble().is_none());
    assert_eq!((s.frame(), s.aim()), (22, Aim::Object(Tool::Mark)));
    // The next time it is lost, a click means the same without choosing again.
    s.finish();
    assert_eq!(s.aim(), Aim::Nothing);
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 30, 40);
    s.follow_ended();
    s.use_tool(Some(Tool::Mark));
    s.use_tool(None);
    s.go_to(Step::Object);
    assert_eq!(s.aim(), Aim::Object(Tool::Mark));
}

#[test]
fn undo_takes_back_one_click_and_stays_at_it() {
    let mut s = by_hand();
    for frame in [0, 2, 4] {
        s.click(frame, place(frame));
    }
    s.undo();
    assert_eq!((frames(&s), s.frame()), (vec![0, 2], 4));
    s.undo();
    assert_eq!((frames(&s), s.frame()), (vec![0], 2));
    assert_eq!(s.aim(), Aim::Object(Tool::Mark));
    s.redo();
    assert_eq!((frames(&s), s.frame()), (vec![0, 2], 4));
    for _ in 0..2 {
        s.undo();
    }
    assert_eq!((s.frame(), s.aim()), (0, Aim::Object(Tool::Mark)));
}

#[test]
fn frames_can_be_skipped_and_gone_back_to() {
    let mut s = by_hand();
    s.click(0, place(0));
    s.skip();
    s.click(4, place(4));
    assert_eq!((frames(&s), s.frame()), (vec![0, 4], 6));
    s.back();
    assert_eq!(s.frame(), 4);
    s.back();
    assert_eq!(s.frame(), 0);
    // Marking a frame again takes the place of the mark there.
    s.click(0, Point::new(9.0, 9.0));
    assert_eq!(s.object().marks[&0].pixel, Point::new(9.0, 9.0));
    assert_eq!((frames(&s).len(), s.frame()), (2, 2));
}

#[test]
fn the_last_mark_can_be_nudged_and_is_shown() {
    let mut s = by_hand();
    s.click(0, place(0));
    s.click(2, place(2));
    for _ in 0..4 {
        s.nudge(Point::new(0.25, 0.0));
    }
    assert_eq!(s.frame(), 2);
    let moved = s.object().marks[&2].pixel;
    assert!((moved - place(2)).distance(Point::new(1.0, 0.0)) < 1e-9);
    // Moving on, and nudging another, is another change.
    s.skip();
    s.click(4, place(4));
    s.nudge(Point::new(0.0, 1.0));
    s.undo();
    assert_eq!(s.object().marks[&4].pixel, place(4));
    s.undo();
    s.undo();
    assert_eq!(s.object().marks[&2].pixel, place(2));
}

#[test]
fn nudges_in_neighbouring_frames_are_undone_apart() {
    let mut s = by_hand();
    s.click(0, place(0));
    s.click(2, place(2));
    s.nudge(Point::new(1.0, 0.0));
    s.back();
    s.nudge(Point::new(1.0, 0.0));
    s.undo();
    assert_eq!(s.object().marks[&0].pixel, place(0));
    assert_ne!(s.object().marks[&2].pixel, place(2));
}

#[test]
fn a_tracked_point_that_is_nudged_is_the_users_own() {
    let mut s = finished();
    s.show(8);
    s.nudge(Point::new(2.0, 0.0));
    let mark = s.object().marks[&8];
    assert_eq!(mark.run, None);
    assert!((mark.cov.sigma_x() - 0.5).abs() < 1e-12);
}

#[test]
fn only_frames_in_use_are_marked() {
    let mut opened = opened();
    opened.project.range = Some(ClipRange {
        start: 10,
        end: 40,
        step: 5.try_into().unwrap(),
    });
    let mut s = Session::new(opened);
    s.skip_length();
    s.use_tool(Some(Tool::Mark));
    assert_eq!(s.frame(), 10);
    // The step of the range already leaves few enough.
    assert_eq!(s.every(), 1);
    s.click(10, place(10));
    assert_eq!(s.frame(), 15);
    s.show(23);
    s.click(23, place(23));
    assert_eq!((frames(&s), s.frame()), (vec![10], 25));
    s.set_every(3);
    s.click(25, place(25));
    assert_eq!(s.frame(), 40);
    s.click(40, place(40));
    assert_eq!((s.frame(), s.aim()), (40, Aim::Nothing));
}

#[test]
fn time_and_height_are_zero_at_the_earliest_mark_whatever_order_they_come_in() {
    let mut s = by_hand();
    s.show(10);
    s.click(10, place(10));
    s.click(12, place(12));
    s.show(4);
    s.click(4, place(4));
    assert_eq!(s.project().zero().place, place(4));
    let start = &s.graph().dots[0];
    assert_eq!((start.frame, start.time, start.value), (4, 0.0, 0.0));
}

/// Dropped from rest and marked every 0.04 s.
fn drop_at(frame: usize) -> Point {
    let t = frame as f64 / 50.0;
    Point::new(200.0, 50.0 + 100.0 * 0.5 * 9.81 * t * t)
}

#[test]
fn a_drop_starts_from_rest_when_its_first_mark_was_put_again() {
    let mut opened = opened();
    opened.clip.times = (0..60).map(|n| n as f64 / 50.0).collect();
    let mut s = Session::new(opened);
    s.draw_line(Point::new(0.0, 0.0), Point::new(100.0, 0.0));
    s.length_text = "1".into();
    s.set_length();
    s.use_tool(Some(Tool::Mark));
    for frame in (0..20).step_by(2) {
        s.click(frame, drop_at(frame));
    }
    s.show(0);
    s.remove_point();
    s.click(0, drop_at(0));
    let start = &s.graph().dots[0];
    assert_eq!((start.frame, start.time, start.value), (0, 0.0, 0.0));
    s.set_curve(Some(Model::Parabola));
    let (speed, g) = (parameter(&s, 1), parameter(&s, 2));
    // Counting from the second mark would give 0.39 m/s here.
    assert!(speed.value.abs() < 1e-6, "{speed:?}");
    assert!((g.value + 9.81).abs() < 1e-6, "{g:?}");
}

#[test]
fn removing_the_only_point_starts_over() {
    let mut s = by_hand();
    s.click(3, place(3));
    s.show(3);
    s.remove_point();
    assert_eq!((frames(&s).len(), s.step()), (0, Step::Object));
}

#[test]
fn zero_leaves_with_the_wrong_point_and_goes_to_the_right_one() {
    let wrong = Point::new(500.0, 50.0);
    let mut marked = by_hand();
    marked.click(4, wrong);
    marked.show(4);
    marked.remove_point();
    let mut followed = session();
    followed.skip_length();
    followed.click(4, wrong);
    let run = started(&mut followed);
    let mark = Mark {
        pixel: wrong,
        ..tracked(4, 4, run)
    };
    followed.follow_step(&step(4, Ok(mark)));
    followed.follow_ended();
    followed.went_wrong_here();
    for mut s in [marked, followed] {
        assert!(frames(&s).is_empty());
        s.use_tool(Some(Tool::Mark));
        s.click(10, place(10));
        assert_eq!(s.project().zero().place, place(10));
        assert_eq!(s.graph().dots[0].value, 0.0);
    }
}

#[test]
fn zero_goes_to_the_first_point_left_when_its_own_is_removed() {
    let mut s = by_hand();
    s.click(0, Point::new(500.0, 50.0));
    s.click(2, place(2));
    s.click(4, place(4));
    s.show(0);
    s.remove_point();
    let first = &s.graph().dots[0];
    assert_eq!((first.frame, first.time, first.value), (2, 0.0, 0.0));
    // One put by the user stays, whatever is removed.
    s.move_zero(Point::new(7.0, 8.0));
    s.show(2);
    s.remove_point();
    assert_eq!(s.project().zero().place, Point::new(7.0, 8.0));
}

#[test]
fn undoing_a_small_move_or_a_removal_leaves_the_user_marking() {
    let mut s = by_hand();
    s.click(0, place(0));
    s.click(2, place(2));
    s.nudge(Point::new(1.0, 0.0));
    s.undo();
    assert_eq!((s.frame(), s.aim()), (2, Aim::Object(Tool::Mark)));
    s.redo();
    assert_eq!((s.frame(), s.aim()), (2, Aim::Object(Tool::Mark)));
    s.remove_point();
    s.undo();
    assert_eq!((s.frame(), s.aim()), (2, Aim::Object(Tool::Mark)));
    assert_eq!(frames(&s), [0, 2]);
}

#[test]
fn undoing_something_else_leaves_the_user_marking() {
    let changes: [fn(&mut Session); 5] = [
        |s| s.move_zero(Point::new(7.0, 8.0)),
        |s| s.turn_axes(0.1),
        |s| s.set_window(9),
        |s| s.set_filmed_at(Some(240.0)),
        |s| s.set_curve(Some(Model::Parabola)),
    ];
    for change in changes {
        let mut s = by_hand();
        s.click(0, place(0));
        s.click(2, place(2));
        let frame = s.frame();
        change(&mut s);
        for travel in [Session::undo, Session::redo] {
            travel(&mut s);
            let now = (s.aim(), s.frame(), s.step());
            assert_eq!(now, (Aim::Object(Tool::Mark), frame, Step::Graph));
        }
        s.click(frame, place(frame));
        assert_eq!(frames(&s), [0, 2, frame]);
    }
}

#[test]
fn undoing_after_marking_is_done_does_not_start_it_again() {
    let mut s = by_hand();
    s.click(0, place(0));
    s.click(2, place(2));
    s.nudge(Point::new(1.0, 0.0));
    s.finish();
    s.undo();
    assert_eq!(
        (s.aim(), s.object().marks[&2].pixel),
        (Aim::Nothing, place(2))
    );
    s.redo();
    assert_eq!(s.aim(), Aim::Nothing);
}

#[test]
fn a_click_while_following_marks_by_hand_once_that_is_chosen() {
    let mut s = session();
    s.skip_length();
    let run = follow(&mut s, 0, 10);
    assert_eq!(s.aim(), Aim::Nothing);
    s.use_tool(Some(Tool::Mark));
    s.follow_step(&step(10, Ok(tracked(10, 0, run))));
    let right = Point::new(50.0, 60.0);
    s.click(10, right);
    assert_eq!(s.take_jobs(), [Job::StopFollowing]);
    assert_eq!(s.object().marks[&10].pixel, right);
    assert_eq!((s.frame(), s.aim()), (12, Aim::Object(Tool::Mark)));
}

#[test]
fn marking_stops_playback() {
    let mut s = by_hand();
    s.play();
    s.click(0, place(0));
    assert!(!s.is_playing());
}

#[test]
fn small_moves_before_and_after_playing_are_undone_apart() {
    let mut s = by_hand();
    s.click(0, place(0));
    s.click(2, place(2));
    s.show(0);
    s.nudge(Point::new(1.0, 0.0));
    s.play();
    s.tick(0.04, true);
    s.nudge(Point::new(1.0, 0.0));
    s.undo();
    assert_ne!(s.object().marks[&0].pixel, place(0));
    assert_eq!(s.object().marks[&2].pixel, place(2));
}

#[test]
fn a_point_moved_directly_is_the_users_own_and_one_step_to_undo() {
    let mut s = finished();
    let before = s.object().marks[&10];
    assert!(before.run.is_some());
    s.show(10);
    for by in [1.0, 2.0, 3.0] {
        s.move_point(before.pixel + Point::new(by, -by));
    }
    s.settle();
    let after = s.object().marks[&10];
    let own = Mark::by_hand(before.time, before.pixel + Point::new(3.0, -3.0), 12.0);
    assert_eq!(after, own);
    let certain = |s: &Session| {
        let rows = &s.analysis().rows;
        rows.iter()
            .find(|r| r.frame == 10)
            .unwrap()
            .state
            .position
            .x
            .sigma
    };
    let by_hand = certain(&s);
    // Never off the picture, and nothing where there is no point.
    s.move_point(Point::new(-50.0, 1e9));
    assert_eq!(s.object().marks[&10].pixel, Point::new(0.0, 480.0));
    s.settle();
    s.undo();
    s.undo();
    assert_eq!((s.object().marks[&10], s.aim()), (before, Aim::Nothing));
    assert!(
        by_hand > 3.0 * certain(&s),
        "it is less certain than tracking"
    );
}

#[test]
fn undoing_a_direct_move_picks_up_no_tool() {
    let mut s = by_hand();
    for frame in (0..FRAMES).step_by(2) {
        s.click(frame, place(frame));
    }
    assert_eq!(s.aim(), Aim::Nothing);
    s.move_point(Point::new(5.0, 5.0));
    s.undo();
    assert_eq!(s.aim(), Aim::Nothing);
}

#[test]
fn an_object_that_has_not_moved_is_marked_where_it_was() {
    let mut s = by_hand();
    assert_eq!(s.place_before(), None);
    s.stay();
    assert!(frames(&s).is_empty());
    s.click(0, place(0));
    s.stay();
    s.stay();
    assert_eq!((frames(&s), s.frame()), (vec![0, 2, 4], 6));
    let marks = &s.object().marks;
    assert!(marks.values().all(|mark| mark.pixel == place(0)));
    // One that is there already is left alone.
    s.show(2);
    assert_eq!(s.place_before(), None);
}

#[test]
fn a_point_tells_its_time_place_and_speed() {
    let mut s = finished();
    s.show(10);
    let text = s.about_point(10);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    let starts = ["t = ", "x = ", "y = ", "speed = "];
    assert!(
        lines.iter().zip(starts).all(|(l, s)| l.starts_with(s)),
        "{text}"
    );
    assert!(lines[1..].iter().all(|l| l.contains('±')), "{text}");
    // With nothing measured there is only the time.
    assert_eq!(by_hand().about_point(3), "t = 0.050 s");
}
