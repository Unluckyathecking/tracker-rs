use super::*;
use std::num::NonZeroUsize;
use tracker_core::project::{Bounce, ClipRange};

#[test]
fn free_fall_is_measured_and_told() {
    let mut s = finished();
    s.set_curve(Some(Model::Parabola));
    assert_eq!(s.fit().unwrap().0, Axis::Y);
    assert!((parameter(&s, 2).value + 9.81).abs() < 1e-6);
    let graph = s.graph();
    assert_eq!(graph.label, "Position up, y (m)");
    assert_eq!(graph.dots[0].value, 0.0);
    s.draw(Kind::Acceleration, Way::Up);
    let curve = s.graph().curve;
    assert!(!curve.is_empty());
    for [_, slope] in curve {
        assert!((slope + 9.81).abs() < 1e-3, "{slope}");
    }
}

#[test]
fn the_error_of_the_scale_is_counted_once() {
    let mut s = finished();
    s.set_curve(Some(Model::Parabola));
    // Two clicks 0.8 pixels out, over 100 pixels.
    let share = 0.8 * 2f64.sqrt() / 100.0;
    let g = parameter(&s, 2);
    assert!(
        (g.sigma / g.value.abs() - share).abs() < 0.05 * share,
        "{g:?}"
    );
    let dot = *s.graph().dots.last().unwrap();
    assert!((dot.sigma - share * dot.value.abs()).abs() < 0.05 * dot.sigma);
}

#[test]
fn zero_starts_where_the_motion_does_until_it_is_moved() {
    let mut s = finished();
    assert_eq!(s.project().zero().place, place(0));
    s.move_zero(Point::new(10.0, 20.0));
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 0, 3);
    assert_eq!(s.project().zero().place, Point::new(10.0, 20.0));
}

#[test]
fn the_fitted_part_ends_on_points_and_survives_slow_motion() {
    let mut s = finished();
    s.set_curve(Some(Model::Line));
    s.set_stretch(Some((0.605, 0.195)));
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-9;
    assert!(near(
        s.fitted_stretch().unwrap(),
        (12.0 / 60.0, 36.0 / 60.0)
    ));
    s.set_filmed_at(Some(240.0));
    assert!(near(s.fitted_stretch().unwrap(), (3.0 / 60.0, 9.0 / 60.0)));
    // Every point can be an end, whatever rounding does to its time.
    for frame in 0..FRAMES - 1 {
        let time = |f: usize| s.analysis().rows[f].state.time;
        let ends = (time(frame), time(FRAMES - 1));
        s.set_stretch(Some(ends));
        assert_eq!(s.fitted_stretch(), Some(ends), "{frame}");
    }
}

#[test]
fn the_clock_tells_the_time_on_the_graph() {
    let mut s = finished();
    assert_eq!(s.clock(30), "0.500 s");
    s.set_filmed_at(Some(240.0));
    assert_eq!(s.clock(30), "0.1250 s");
    s.adjust("part of the video", |p| {
        p.range = Some(ClipRange {
            start: 12,
            end: FRAMES - 1,
            step: NonZeroUsize::MIN,
        });
    });
    assert_eq!(s.clock(0), "−0.0500 s");
    for row in &s.analysis().rows {
        assert_eq!(s.time(row.frame), row.state.time);
    }
}

#[test]
fn an_end_of_the_fitted_part_moves_by_points_and_not_past_the_other() {
    let mut s = finished();
    s.adjust("part of the video", |p| {
        p.range = Some(ClipRange {
            start: 0,
            end: FRAMES - 1,
            step: NonZeroUsize::new(5).unwrap(),
        });
    });
    s.set_curve(Some(Model::Line));
    let rows = s.analysis().rows.iter();
    let times: Vec<f64> = rows.map(|row| row.state.time).collect();
    let last = times.len() - 1;
    let ends = |s: &Session| s.fitted_stretch().unwrap();
    s.step_stretch(End::First, 1);
    assert_eq!(ends(&s), (times[1], times[last]));
    s.step_stretch(End::Second, 1);
    s.step_stretch(End::Second, -2);
    assert_eq!(ends(&s), (times[1], times[last - 2]));
    s.move_stretch(End::First, 99.0);
    assert_eq!(ends(&s), (times[last - 2], times[last - 2]));
    s.move_stretch(End::First, -1.0);
    assert_eq!(ends(&s), (times[0], times[last - 2]));
}

#[test]
fn a_rate_that_cannot_be_saved_is_refused() {
    let mut s = finished();
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e19] {
        s.set_filmed_at(Some(rate));
        assert_eq!(s.project().filmed_at, None, "{rate}");
    }
    for rate in [1e-9, 1e18] {
        s.set_filmed_at(Some(rate));
        assert_eq!(s.project().filmed_at, Some(rate));
        assert!(s.project().to_bytes().is_ok());
    }
}

#[test]
fn the_curve_follows_the_graph_from_height_to_distance() {
    let mut s = finished();
    s.set_curve(Some(Model::Line));
    s.draw(Kind::Position, Way::Across);
    assert_eq!(s.fit().unwrap().0, Axis::X);
    assert!((parameter(&s, 1).value - 1.5).abs() < 1e-6);
    // Undoing that takes the graph back as well.
    s.undo();
    assert_eq!((s.way(), s.fit().unwrap().0), (Way::Up, Axis::Y));
    s.draw(Kind::Velocity, Way::Overall);
    assert!(s.fit().is_none() && s.fitted_stretch().is_none());
}

#[test]
fn using_a_part_of_the_video_counts_from_there_until_it_is_undone() {
    let mut s = finished();
    let start = |s: &Session| {
        let dot = s.graph().dots[0];
        (dot.frame, dot.time, dot.value)
    };
    s.adjust("part of the video", |p| {
        p.range = Some(ClipRange {
            start: 10,
            end: FRAMES - 1,
            step: NonZeroUsize::MIN,
        });
    });
    assert_eq!(s.project().zero().place, place(10));
    assert_eq!(start(&s), (10, 0.0, 0.0));
    s.undo();
    assert_eq!(s.project().zero().place, place(0));
    assert_eq!(start(&s), (0, 0.0, 0.0));
}

#[test]
fn an_unlikely_filming_speed_is_told_with_the_results() {
    let mut session = finished();
    // The mean rate of a clip is never quite what the camera says.
    let rate = session.project().clip.rate;
    for (filmed_at, start) in [
        (None, None),
        (Some(1.0), Some("The filming speed is slower")),
        (Some(0.8 * rate), Some("The filming speed is slower")),
        (Some(0.999 * rate), None),
        (Some(rate), None),
        (Some(240.0), None),
        (Some(1920.0), None),
        (Some(24_000.0), Some("The filming speed is faster")),
    ] {
        session.set_filmed_at(filmed_at);
        let remarks = session.remarks();
        let told = remarks.iter().find(|r| r.text.contains("filming speed"));
        assert_eq!(told.is_some(), start.is_some(), "{filmed_at:?}");
        if let (Some(told), Some(start)) = (told, start) {
            // A time-lapse is right, so it is no warning, but it stays in sight.
            assert!(told.is_advice && !told.is_warning);
            assert!(told.text.starts_with(&format!("Note: {start}")));
        }
    }
}

/// The side with fewer points could not be had, as the curve takes the one with the most.
#[test]
fn an_end_moved_across_a_marked_bounce_takes_the_side_it_lands_on() {
    let mut s = finished();
    s.set_curve(Some(Model::Line));
    let time = |s: &Session, frame: usize| s.analysis().rows[frame].state.time;
    let last = FRAMES - 1;
    s.mark_bounce(Bounce::after(9), None).unwrap();
    let (small, large) = ((time(&s, 0), time(&s, 9)), (time(&s, 10), time(&s, last)));
    let ends = |s: &Session| s.fitted_stretch().unwrap();
    assert_eq!(ends(&s), large);
    let to = time(&s, 4);
    s.move_stretch(End::First, to);
    assert_eq!(ends(&s), small);
    // Still held by the pointer.
    s.move_stretch(End::First, to);
    assert_eq!(ends(&s), (to, small.1));
    s.move_stretch(End::Second, 99.0);
    assert_eq!(ends(&s), large);
    // With keys, over the points inside a mark as well.
    let wide = Bounce {
        before: 9,
        after: 13,
    };
    s.mark_bounce(wide, Some(Bounce::after(9))).unwrap();
    s.set_stretch(None);
    s.step_stretch(End::First, -1);
    assert_eq!(ends(&s), small);
    s.step_stretch(End::Second, 1);
    assert_eq!(ends(&s), (time(&s, 13), time(&s, last)));
}
