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
