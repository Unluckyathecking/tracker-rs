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
    const WHY: &str = "The curve uses 5 places that have not been checked. ";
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

/// It is wrong whichever object is chosen, and nobody would see it otherwise.
#[test]
fn the_curve_of_another_object_through_places_to_check_is_told_with_its_name() {
    const WHY: &str = "Object A: The curve uses 5 places that have not been checked. ";
    let mut s = lost();
    s.finish();
    s.set_curve(Some(Model::Parabola));
    s.add_object();
    s.use_tool(Some(Tool::Mark));
    s.set_every(1);
    for frame in 0..5 {
        s.click(frame, place(frame) + Point::new(200.0, 0.0));
    }
    s.use_tool(None);
    let says = |s: &Session| s.warnings().iter().any(|w| w.starts_with(WHY));
    assert!(says(&s), "{:?}", s.warnings());
    let places = s.project().to_check(0);
    s.edit("checking", |p| p.confirm(0, &places));
    assert!(!says(&s));
}
