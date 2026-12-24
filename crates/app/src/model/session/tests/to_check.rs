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
    let warning = "The curve uses 5 places that have not been checked. ";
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

#[test]
fn places_to_check_belong_to_their_object() {
    let mut s = lost();
    s.finish();
    let all = s.to_check();
    s.add_object();
    s.use_tool(Some(Tool::Mark));
    s.set_every(1);
    for frame in 0..5 {
        s.click(frame, place(frame) + Point::new(200.0, 0.0));
    }
    s.use_tool(None);
    let counts = |s: &Session| -> Vec<usize> { s.objects().iter().map(|o| o.to_check).collect() };
    assert!(s.to_check().is_empty() && !s.check_after(0));
    assert_eq!(counts(&s), [5, 0]);
    s.choose_object(0);
    assert_eq!(s.to_check(), all);
    assert!(s.check_after(0) && s.frame() == 15);
    s.confirm(&all);
    assert_eq!(counts(&s), [0, 0]);
    s.choose_object(1);
    s.undo();
    assert_eq!((s.chosen_object().place, s.to_check()), (0, all));
}
