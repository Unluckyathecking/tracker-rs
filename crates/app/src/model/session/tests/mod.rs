use super::*;
use crate::model::testing::{FRAMES, place, session, step, tracked};
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::track::Miss;

mod by_hand;
mod following;
mod settings;

fn set_length(s: &mut Session, text: &str) {
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    s.length_text = text.into();
    s.set_length();
}

/// The number that the job just started gives its marks.
fn started(s: &mut Session) -> u32 {
    match s.take_jobs()[..] {
        [.., Job::Follow { run, .. }] => run,
        ref other => panic!("{other:?}"),
    }
}

/// Click in frame `start`, and find the object in every frame up to `end`.
fn follow(s: &mut Session, start: usize, end: usize) -> u32 {
    s.show(start);
    s.click(start, place(start));
    let run = started(s);
    for frame in start..end {
        s.follow_step(&step(frame, Ok(tracked(frame, start, run))));
    }
    run
}

fn missed(s: &mut Session, frame: usize, why: Miss) {
    s.follow_step(&step(frame, Err(why)));
}

fn finished() -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 0, FRAMES);
    s.follow_ended();
    s.caught_up();
    s
}

/// Lost from frame 20 on.
fn lost() -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 0, 20);
    for frame in 20..30 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    s.caught_up();
    s
}

fn frames(s: &Session) -> Vec<usize> {
    s.object().marks.keys().copied().collect()
}

fn parameter(s: &Session, k: usize) -> tracker_core::geom::Measured {
    s.fit().unwrap().1.as_ref().unwrap().parameters[k]
}

#[test]
fn each_step_leads_to_the_next() {
    let mut s = session();
    assert_eq!((s.step(), s.aim()), (Step::Length, Aim::Length));
    set_length(&mut s, "1");
    assert_eq!(
        (s.step(), s.aim()),
        (Step::Object, Aim::Object(Tool::Follow))
    );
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
fn redoing_the_length_keeps_the_points_and_the_fit() {
    let mut s = finished();
    s.set_curve(Some(Model::Parabola));
    s.go_to(Step::Length);
    assert_eq!(s.length_text, "1");
    set_length(&mut s, "2");
    assert_eq!((s.step(), frames(&s).len()), (Step::Graph, FRAMES));
    assert!((parameter(&s, 2).value + 2.0 * 9.81).abs() < 1e-6);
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
fn a_project_with_several_objects_keeps_them_all_and_says_so() {
    let mut opened = crate::model::testing::opened();
    for name in ["Cue ball", "Red"] {
        opened.project.objects.push(TrackedObject::new(name));
    }
    opened.project.put(1, 5, tracked(5, 5, 0));
    let before = opened.project.clone();
    let mut s = Session::new(opened);
    assert_eq!((s.object().name.as_str(), s.frame()), ("Red", 5));
    assert_eq!(s.project(), &before);
    let remarks = s.remarks();
    let told = remarks.iter().find(|r| r.text.contains("\"Red\"")).unwrap();
    assert!(!told.is_warning, "nothing is wrong");
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 10, 20);
    assert_eq!(s.project().objects[0], before.objects[0]);
    assert_eq!(s.object().marks.len(), 11);
}

#[test]
fn a_new_project_has_an_object_but_nothing_to_save() {
    let s = session();
    assert_eq!(s.project().objects.len(), 1);
    assert!(!s.is_unsaved() && s.can_undo().is_none());
    assert!(s.warnings().is_empty());
}

#[test]
fn a_curve_that_cannot_be_fitted_is_the_first_warning() {
    let mut s = session();
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 0, 2);
    s.follow_ended();
    s.set_curve(Some(Model::Parabola));
    let warnings = s.warnings();
    assert_eq!(Some(&Err(warnings[0].clone())), s.fit().map(|fit| fit.1));
    assert!(warnings[1].contains("No scale"), "{warnings:?}");
}

#[test]
fn what_the_core_notes_about_a_curve_is_told_before_the_rest() {
    let mut s = session();
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 0, FRAMES);
    s.follow_ended();
    s.caught_up();
    s.set_curve(Some(Model::Parabola));
    let told = |s: &Session| s.warnings().iter().any(|w| w.contains("off the curve"));
    assert!(!told(&s));
    s.show(30);
    s.nudge(Point::new(0.0, -15.0));
    let warnings = s.warnings();
    assert!(
        warnings[0].starts_with("The point in frame 30 lies "),
        "{warnings:?}"
    );
    s.set_curve(None);
    assert_eq!(s.warnings(), warnings[1..]);
}

/// Swinging up and down twice a second.
fn swinging() -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    s.click(0, place(0));
    let run = started(&mut s);
    for frame in 0..FRAMES {
        let mut mark = tracked(frame, 0, run);
        mark.pixel.y = 240.0 - 50.0 * (2.0 * std::f64::consts::TAU * mark.time).sin();
        s.follow_step(&step(frame, Ok(mark)));
    }
    s.follow_ended();
    s.caught_up();
    s
}

#[test]
fn what_the_scale_leaves_out_is_said_of_lengths_only() {
    let mut s = session();
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 0, FRAMES);
    s.follow_ended();
    s.caught_up();
    assert_eq!(s.left_out(), None, "there is no scale");

    let mut s = swinging();
    let all = s.analysis().not_covered.clone();
    assert!(!all.is_empty());
    assert_eq!(s.left_out(), Some(all.as_str()));
    assert!(!s.about_uncertainties().contains(&all), "or it shows twice");
    s.set_curve(Some(Model::Line));
    assert_eq!(s.left_out(), Some(all.as_str()));
    assert!(!s.about_uncertainties().contains(&all));
    // Its main number is a time, but it has lengths among the others.
    s.set_curve(Some(Model::Sine));
    assert!((parameter(&s, 3).value - 0.5).abs() < 1e-3);
    assert_eq!(s.left_out(), None);
    assert!(s.about_uncertainties().contains(&all));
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
