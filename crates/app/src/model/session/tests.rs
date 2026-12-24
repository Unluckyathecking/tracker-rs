use super::*;
use crate::model::testing::{FRAMES, mark, session};
use tracker_core::calibration::Scale;
use tracker_core::follow;
use tracker_core::track::Miss;

const CLICK: Point = Point::new(100.0, 300.0);

fn set_length(s: &mut Session, text: &str) {
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    s.length_text = text.into();
    s.set_length();
}

/// Follow from `start`, finding the object in every frame up to `end`.
fn follow(s: &mut Session, start: usize, end: usize) {
    s.show(start);
    s.click(start, CLICK);
    s.follow_begun(start, mark(start));
    for frame in start + 1..end {
        found(s, frame);
    }
}

fn found(s: &mut Session, frame: usize) {
    let found = Ok(mark(frame));
    s.follow_step(follow::Step { frame, found });
}

fn missed(s: &mut Session, frame: usize, why: Miss) {
    let found = Err(why);
    s.follow_step(follow::Step { frame, found });
}

fn finished() -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 0, FRAMES);
    s.follow_ended();
    s.caught_up();
    s
}

#[test]
fn each_step_leads_to_the_next() {
    let mut s = session();
    assert_eq!((s.step(), s.aim()), (Step::Length, Aim::Length));
    set_length(&mut s, "1");
    assert_eq!((s.step(), s.aim()), (Step::Object, Aim::Follow));
    follow(&mut s, 0, FRAMES);
    assert_eq!((s.step(), s.aim()), (Step::Graph, Aim::Nothing));
    s.follow_ended();
    assert!(s.trouble().is_none());
    s.caught_up();
    assert_eq!(s.graph().dots.len(), FRAMES);
}

#[test]
fn a_length_in_centimetres_gives_a_graph_in_metres() {
    let mut s = session();
    set_length(&mut s, "30 cm");
    let calibration = &s.project().calibration;
    assert_eq!(calibration.unit, "m");
    assert!(matches!(calibration.scale, Some(Scale::Line { length, .. }) if length == 0.3));
}

#[test]
fn free_fall_is_measured_and_told() {
    let mut s = finished();
    s.set_curve(Some(Model::Parabola));
    let (axis, fit) = s.fit().unwrap();
    assert_eq!(axis, Axis::Y);
    let g = fit.as_ref().unwrap().parameters[2].value;
    assert!((g + 9.81).abs() < 1e-6, "{g}");
    let graph = s.graph();
    assert_eq!(graph.label, "Position up, y (m)");
    assert_eq!(graph.dots[0].value, 0.0);
    for [_, slope] in {
        s.draw(Kind::Acceleration, Way::Up);
        s.graph().curve
    } {
        assert!((slope + 9.81).abs() < 1e-3, "{slope}");
    }
}

#[test]
fn zero_starts_where_the_motion_does_until_it_is_moved() {
    let mut s = finished();
    assert_eq!(s.project().calibration.origin, mark(0).pixel);
    s.move_zero(Point::new(10.0, 20.0));
    follow(&mut s, 0, 3);
    assert_eq!(s.project().calibration.origin, Point::new(10.0, 20.0));
}

#[test]
fn losing_the_object_shows_where_and_one_click_carries_on() {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 0, 20);
    for frame in 20..30 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    let trouble = s.trouble().unwrap();
    assert_eq!((trouble.frame, trouble.why), (20, Miss::Unlike));
    assert_eq!((s.frame(), s.aim()), (20, Aim::Follow));
    follow(&mut s, 25, FRAMES);
    s.follow_ended();
    assert!(s.trouble().is_none());
    assert_eq!(s.project().marks.len(), FRAMES - 5);
}

#[test]
fn a_miss_that_was_made_good_is_not_trouble() {
    let mut s = session();
    follow_with_gap(&mut s);
    assert!(s.trouble().is_none());
    assert_eq!(s.project().marks.len(), 9);
}

fn follow_with_gap(s: &mut Session) {
    s.skip_length();
    follow(s, 0, 5);
    missed(s, 5, Miss::Vague);
    for frame in 6..10 {
        found(s, frame);
    }
    s.follow_ended();
}

#[test]
fn a_whole_run_is_undone_at_once_and_redone() {
    let mut s = finished();
    s.undo();
    assert!(s.project().marks.is_empty());
    assert_eq!(s.step(), Step::Object);
    s.redo();
    assert_eq!((s.project().marks.len(), s.step()), (FRAMES, Step::Graph));
    s.undo();
    s.undo();
    assert_eq!((s.step(), s.can_undo()), (Step::Length, None));
}

#[test]
fn undoing_during_a_run_stops_it() {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 0, 10);
    s.take_jobs();
    s.undo();
    assert_eq!(s.take_jobs(), [Job::StopFollowing]);
    found(&mut s, 11);
    assert!(s.project().marks.is_empty());
}

#[test]
fn redoing_the_length_keeps_the_points_and_the_fit() {
    let mut s = finished();
    s.set_curve(Some(Model::Parabola));
    s.go_to(Step::Length);
    assert_eq!(s.length_text, "1");
    set_length(&mut s, "2");
    assert_eq!(s.step(), Step::Graph);
    assert_eq!(s.project().marks.len(), FRAMES);
    let (_, fit) = s.fit().unwrap();
    let g = fit.as_ref().unwrap().parameters[2].value;
    assert!((g + 2.0 * 9.81).abs() < 1e-6);
}

#[test]
fn a_new_line_changes_nothing_until_its_length_is_given() {
    let mut s = finished();
    s.go_to(Step::Length);
    let before = s.project().clone();
    s.draw_line(Point::new(0.0, 0.0), Point::new(90.0, 0.0));
    s.finish_line();
    assert_eq!(s.project(), &before);
    s.undo();
    assert!(!s.is_drafting());
    assert_eq!(s.project(), &before);
}

#[test]
fn clicking_again_keeps_the_points_before() {
    let mut s = finished();
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 30, 40);
    s.follow_ended();
    let frames: Vec<_> = s.project().marks.keys().copied().collect();
    assert_eq!(frames, (0..40).collect::<Vec<_>>());
}

#[test]
fn points_can_be_put_by_hand_one_after_another() {
    let mut s = session();
    s.skip_length();
    s.use_tool(Some(Tool::Place));
    s.click(3, CLICK);
    s.click(4, CLICK);
    assert_eq!((s.frame(), s.aim()), (5, Aim::Place));
    let marks = &s.project().marks;
    assert!(marks[&3].by_hand && marks[&4].time == 4.0 / 60.0);
    s.show(4);
    s.remove_point();
    assert_eq!(s.project().marks.len(), 1);
}

#[test]
fn slow_motion_stretches_time_and_the_chosen_part_with_it() {
    let mut s = finished();
    s.set_curve(Some(Model::Line));
    s.set_stretch(Some((0.6, 0.2)));
    let points = |s: &Session| {
        let (from, to) = s.fitted_stretch().unwrap();
        let inside = |t: &f64| (from - 1e-9..=to + 1e-9).contains(t);
        let times = s.analysis().rows.iter().map(|r| r.state.time);
        times.filter(inside).count()
    };
    let before = points(&s);
    s.set_filmed_at(Some(240.0));
    assert_eq!(
        s.fitted_stretch().map(|r| (r.1 * 1e6).round()),
        Some(150_000.0)
    );
    assert_eq!(points(&s), before);
}

#[test]
fn a_click_on_the_graph_shows_that_frame() {
    let mut s = finished();
    s.show_time(0.252);
    assert_eq!(s.frame(), 15);
    s.show_time(99.0);
    assert_eq!(s.frame(), FRAMES - 1);
}

#[test]
fn playing_waits_for_pictures_and_stops_at_the_end() {
    let mut s = finished();
    s.show(FRAMES - 1);
    s.play();
    assert_eq!(s.frame(), 0);
    s.tick(0.05, false);
    assert_eq!(s.frame(), 0);
    s.tick(0.05, true);
    assert_eq!(s.frame(), 3);
    for _ in 0..30 {
        s.tick(0.05, true);
    }
    assert!(!s.is_playing() && s.frame() == FRAMES - 1);
}

#[test]
fn the_curve_follows_the_graph_from_height_to_distance() {
    let mut s = finished();
    s.set_curve(Some(Model::Line));
    s.draw(Kind::Position, Way::Across);
    let (axis, fit) = s.fit().unwrap();
    assert_eq!(axis, Axis::X);
    assert!((fit.as_ref().unwrap().parameters[1].value - 1.5).abs() < 1e-6);
}

#[test]
fn marks_beyond_the_end_of_the_clip_are_ignored() {
    let mut opened = crate::model::testing::opened();
    opened.project.marks.insert(5, mark(5));
    opened.project.marks.insert(9999, mark(5));
    let s = Session::new(opened);
    assert_eq!((s.step(), s.project().marks.len()), (Step::Graph, 1));
}
