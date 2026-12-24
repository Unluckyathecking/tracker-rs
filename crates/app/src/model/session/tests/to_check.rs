use super::*;

/// One step back must bring back the places and what was known of them together.
#[test]
fn undo_brings_back_places_with_their_marks_and_confirmations() {
    let mut s = lost();
    let last = s.project().to_check(0);
    assert_eq!(last.last(), Some(&19));
    // Checked in one go, and then followed again from before them.
    s.edit("checking", |p| p.confirm(0, &last));
    assert!(s.project().to_check(0).is_empty());
    let checked = s.project().clone();
    follow(&mut s, 10, 20);
    for frame in 20..30 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    assert_eq!(s.project().to_check(0), last);
    s.undo();
    assert_eq!(*s.project(), checked);
    s.undo();
    assert_eq!(s.project().to_check(0), last);
    s.redo();
    assert_eq!(*s.project(), checked);
}

/// Moving a place says that it is right, which nobody can tell without seeing it.
#[test]
fn an_arrow_key_shows_a_place_to_check_before_it_moves_it() {
    let mut s = lost();
    let (places, at) = (s.project().to_check(0), s.object().marks[&19]);
    assert_eq!(places.last(), Some(&19));
    s.show(25);
    s.use_tool(Some(Tool::Mark));
    s.nudge(Point::new(1.0, 0.0));
    assert_eq!((s.frame(), s.object().marks[&19]), (19, at));
    assert_eq!(s.project().to_check(0), places);
    s.nudge(Point::new(1.0, 0.0));
    assert_ne!(s.object().marks[&19], at);
    assert!(!s.project().to_check(0).contains(&19));
}

/// Until then nobody knows whether the numbers of the curve are right.
#[test]
fn a_curve_through_places_to_check_says_so_before_anything_else() {
    const WHY: &str = "The curve uses 5 unchecked places. ";
    let mut s = lost();
    let says = |s: &Session| s.warnings().iter().any(|w| w.starts_with(WHY));
    let ask = "Check the last 5 places before this.";
    assert_eq!(s.check_before().as_deref(), Some(ask));
    assert!(!says(&s));
    s.set_curve(Some(Model::Parabola));
    assert!(matches!(s.fit(), Some((_, Ok(_)))));
    assert!(s.warnings()[0].starts_with(WHY), "{:?}", s.warnings());

    let places = s.project().to_check(0);
    s.edit("checking", |p| p.confirm(0, &places));
    assert!(!says(&s));
    s.undo();
    assert!(says(&s));
    s.set_curve(None);
    assert!(!says(&s));
}

/// Places that may be wrong come first, and then what to do about the wrong period. That the
/// curve misses is true of every real swing.
#[test]
fn the_height_of_a_swing_is_told_between_places_to_check_and_a_curve_that_misses() {
    let mut s = session();
    set_length(&mut s, "1");
    s.track(0, circle(place(0)));
    let run = started(&mut s);
    for frame in 0..47 {
        let mut mark = tracked(frame, 0, run);
        let turns = 2.0 * mark.time;
        let angle = 0.5 * (-0.3 * mark.time).exp() * (std::f64::consts::TAU * turns).cos();
        mark.pixel = Point::new(320.0 + 200.0 * angle.sin(), 60.0 + 200.0 * angle.cos());
        s.follow_step(&step(frame, Ok(mark)));
    }
    for frame in 47..57 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    s.caught_up();
    s.draw(Kind::Position, Way::Up);
    s.set_curve(Some(Model::Sine));
    let warnings = s.warnings();
    let starts = [
        "The curve uses 5 unchecked places",
        "For the period of the swing",
        "The curve misses",
    ];
    for (warning, start) in warnings.iter().zip(starts) {
        assert!(warning.starts_with(start), "{warnings:?}");
    }
    assert!(warnings.len() >= starts.len(), "{warnings:?}");
}
