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
    const WHY: &str = "Object A: The curve uses 5 unchecked places. ";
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

#[test]
fn each_place_can_be_kept_moved_or_removed_and_brought_back() {
    let mut s = lost();
    let all = [15, 16, 17, 18, 19];
    assert_eq!((s.to_check(), s.frame()), (all.to_vec(), 20));
    let words = s.about_to_check();
    assert!(words.starts_with("Check the last 5 places before this. "));
    assert!(s.check_after(20) && s.frame() == 15);
    assert!(s.about_to_check().starts_with("Is the ring"));
    s.confirm(&[15]);
    assert!(s.check_after(15) && s.frame() == 16);
    // One click puts it right and goes on to the next one, however far apart points
    // by hand usually are.
    s.use_tool(Some(Tool::Mark));
    s.click(16, place(17));
    assert_eq!((s.to_check(), s.frame()), (all[2..].to_vec(), 17));
    s.remove_point();
    assert!(!frames(&s).contains(&17));
    assert!(s.check_after(17) && s.frame() == 18);
    s.confirm(&all);
    assert!(!s.check_after(18) && s.to_check().is_empty());
    for left in (1..4).rev() {
        s.undo();
        assert_eq!(s.to_check(), all[left..]);
    }
    s.undo();
    assert_eq!(s.to_check(), all);
}

#[test]
fn the_graph_and_the_curve_say_how_many_there_are() {
    let mut s = lost();
    s.finish();
    s.set_curve(Some(Model::Parabola));
    let warning = "The curve uses 5 unchecked places. ";
    let warns = |s: &Session| s.warnings().iter().any(|w| w.starts_with(warning));
    let marked = |s: &Session| s.graph().dots.iter().filter(|dot| dot.to_check).count();
    assert!(warns(&s) && marked(&s) == 5);
    // It ends on the last point, which is one of them.
    assert!(s.about_to_check().starts_with("Is the ring"));
    s.show(0);
    assert!(s.about_to_check().contains("where the object was lost"));
    s.confirm(&s.to_check());
    assert!(!warns(&s) && marked(&s) == 0);
}

#[test]
fn nothing_is_confirmed_while_more_may_come() {
    let mut s = session();
    s.skip_length();
    let run = follow(&mut s, 0, 20);
    missed(&mut s, 20, Miss::Unlike);
    let doubted = s.to_check();
    s.confirm(&doubted);
    assert_eq!((s.to_check(), s.can_check()), (doubted, false));
    s.follow_step(&step(21, Ok(tracked(21, 0, run))));
    s.follow_ended();
    assert!(s.can_check() && s.to_check().contains(&21));
}

/// A short window has room for one of them.
#[test]
fn unchecked_places_are_told_before_a_curve_that_misses() {
    let mut s = lost();
    s.set_curve(Some(Model::Line));
    let told = s.warnings();
    assert!(
        told[0].starts_with("The curve uses 5 unchecked places"),
        "{told:?}"
    );
    assert!(told[1].starts_with("The curve misses"), "{told:?}");
}

#[test]
fn going_on_without_an_answer_passes_every_place_and_confirms_none() {
    let mut s = lost();
    let all = s.to_check();
    let mut seen = Vec::new();
    for _ in 0..=all.len() {
        assert!(s.check_after(s.frame()));
        seen.push(s.frame());
    }
    assert_eq!(seen, [15, 16, 17, 18, 19, 15]);
    assert_eq!(s.to_check(), all);
}
