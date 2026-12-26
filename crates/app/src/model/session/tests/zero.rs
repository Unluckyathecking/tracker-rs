//! What is told when one object moves the zero of another.

use super::objects::two;
use super::*;
use crate::model::testing::RATE;
use tracker_core::project::ClipRange;

/// Both objects are clicked in these frames, the second one lower down.
fn both(first: &[usize], second: &[usize]) -> Session {
    let mut s = session();
    set_length(&mut s, "1");
    mark(&mut s, first, 0.0);
    s.add_object();
    mark(&mut s, second, 50.0);
    s
}

fn mark(s: &mut Session, frames: &[usize], below: f64) {
    s.use_tool(Some(Tool::Mark));
    for frame in frames {
        s.click(*frame, place(*frame) + Point::new(0.0, below));
    }
    s.use_tool(None);
}

/// The first warning, if it is about the zero.
fn told(s: &Session) -> Option<String> {
    let first = s.warnings().into_iter().next();
    first.filter(|text| text.contains(" now measured from ") || text.contains(" now timed from "))
}

fn values(s: &Session, place: usize) -> Vec<(f64, f64)> {
    let project = s.project();
    let rows = project.analyse(&project.objects[place]).unwrap().rows;
    let of = |row: &tracker_core::analysis::Row| (row.state.time, row.state.position.y.value);
    rows.iter().map(of).collect()
}

const REMOVED: &str =
    "Object B is now measured from its own first point, because you removed Object A.";
const BACK: &str = "Object B is now measured from the first point of Object A.";
const NEW: &str = "Object B is now measured from the new first point of Object A.";

#[test]
fn nothing_done_to_the_second_object_moves_the_first_or_says_anything() {
    let mut s = both(&[10, 15, 20], &[12, 18]);
    let before = values(&s, 0);
    let is_as_before = |s: &Session, what: &str| {
        assert_eq!(values(s, 0), before, "{what}");
        assert_eq!(told(s), None, "{what}");
    };
    is_as_before(&s, "marked");
    mark(&mut s, &[4], 50.0);
    is_as_before(&s, "marked before the first");
    assert!(values(&s, 1)[0].0 < 0.0);
    s.hide_object(1, true);
    is_as_before(&s, "hidden");
    s.choose_object(1);
    s.show(4);
    s.remove_point();
    is_as_before(&s, "a point removed");
    s.restart_object(1);
    is_as_before(&s, "started again");
    mark(&mut s, &[2, 9], 50.0);
    is_as_before(&s, "marked again");
    s.remove_object(1);
    is_as_before(&s, "removed");
}

#[test]
fn removing_the_first_object_says_where_the_second_is_measured_from() {
    let mut s = both(&[10, 15], &[12, 18]);
    let before = values(&s, 1);
    s.remove_object(0);
    assert_eq!(told(&s).as_deref(), Some(REMOVED));
    assert_eq!(values(&s, 0)[0], (0.0, 0.0));
    // Going back moves it too, so what was said is put right.
    s.undo();
    assert_eq!((told(&s).as_deref(), values(&s, 1)), (Some(BACK), before));
    s.redo();
    assert_eq!(told(&s).as_deref(), Some(REMOVED));
}

#[test]
fn a_first_or_earlier_point_of_the_first_object_moves_the_second() {
    let mut s = session();
    set_length(&mut s, "1");
    s.add_object();
    mark(&mut s, &[12, 18], 50.0);
    assert_eq!(told(&s), None);
    s.choose_object(0);
    mark(&mut s, &[14, 16], 0.0);
    assert_eq!(told(&s).as_deref(), Some(BACK));
    s.set_curve(Some(Model::Line));
    assert_eq!(told(&s), None);
    mark(&mut s, &[10], 0.0);
    assert_eq!(told(&s).as_deref(), Some(NEW));
    s.undo();
    assert_eq!(told(&s).as_deref(), Some(NEW));
}

/// Looking about is no reason to stop saying it, and the next change is.
#[test]
fn it_is_said_until_the_next_change() {
    let mut s = both(&[10, 15], &[12, 18]);
    s.add_object();
    mark(&mut s, &[13], 90.0);
    s.remove_object(0);
    let others = "The other objects are now measured from the first point of Object B, because \
                  you removed Object A.";
    assert_eq!(told(&s).as_deref(), Some(others));
    s.choose_object(0);
    s.show(12);
    assert_eq!(told(&s).as_deref(), Some(others));
    s.set_curve(Some(Model::Line));
    assert_eq!(told(&s), None);
}

#[test]
fn starting_the_first_object_again_moves_the_zero_away_and_back() {
    let mut s = both(&[10, 15], &[12, 18]);
    s.restart_object(0);
    let away = "Object B is now measured from its own first point, because Object A has no points \
                now.";
    assert_eq!(told(&s).as_deref(), Some(away));
    // Still there after the last of several clicks, when the graph is looked at.
    mark(&mut s, &[8, 11, 14], 0.0);
    assert_eq!(told(&s).as_deref(), Some(BACK));
}

/// Follow the object chosen from this frame on, until nothing more comes.
fn follow_from(s: &mut Session, start: usize) {
    s.use_tool(Some(Tool::Follow));
    follow(s, start, start + 20);
    s.follow_ended();
    s.caught_up();
}

/// The last points and the end of a run can come at once, and are no other change.
#[test]
fn what_a_run_did_is_told_after_its_end() {
    let mut s = two();
    s.restart_object(0);
    follow_from(&mut s, 0);
    assert_eq!(told(&s).as_deref(), Some(BACK));
    s.set_curve(Some(Model::Line));
    assert_eq!(told(&s), None);

    let mut s = session();
    set_length(&mut s, "1");
    s.add_object();
    mark(&mut s, &[12, 18], 50.0);
    s.choose_object(0);
    follow_from(&mut s, 14);
    assert_eq!(told(&s).as_deref(), Some(BACK));
    // A run that moves no zero leaves it as true as before.
    follow_from(&mut s, 16);
    assert_eq!(told(&s).as_deref(), Some(BACK));
    follow_from(&mut s, 9);
    assert_eq!(told(&s).as_deref(), Some(NEW));
}

/// The click is taken back, so all is measured as it was before it.
#[test]
fn a_click_that_led_nowhere_changes_nothing_that_is_told() {
    let lose_at_once = |s: &mut Session| {
        s.use_tool(Some(Tool::Follow));
        s.track(8, circle(place(8)));
        let run = started(s);
        s.follow_step(&step(8, Ok(tracked(8, 8, run))));
        missed(s, 9, Miss::Unlike);
        s.follow_ended();
        assert!(s.was_lost_at_once());
    };
    let mut s = both(&[10, 15], &[12, 18]);
    s.restart_object(0);
    let before = told(&s);
    assert!(before.is_some());
    lose_at_once(&mut s);
    assert_eq!(told(&s), before);

    s.choose_object(1);
    s.go_to(Step::Graph);
    s.set_curve(Some(Model::Line));
    assert_eq!(told(&s), None);
    s.choose_object(0);
    lose_at_once(&mut s);
    assert_eq!(told(&s), None);
    // This does bring the first point back.
    s.undo();
    assert_eq!(told(&s).as_deref(), Some(BACK));
}

#[test]
fn nothing_is_told_that_is_no_longer_so() {
    let mut s = both(&[10, 15], &[12, 18]);
    s.restart_object(0);
    assert!(told(&s).is_some());
    s.restart_object(1);
    assert_eq!(told(&s), None, "nothing has a zero");
    s.choose_object(0);
    mark(&mut s, &[8, 11], 0.0);
    assert_eq!(told(&s), None, "only the first has points");
    s.choose_object(1);
    mark(&mut s, &[9, 13], 50.0);
    assert_eq!(told(&s), None, "measured from the first as ever");

    let mut s = both(&[10, 15], &[12, 18]);
    s.restart_object(0);
    s.remove_object(1);
    assert_eq!(told(&s), None, "the second is gone");
}

/// Its name and why are as they are now, not as they were.
#[test]
fn what_is_told_keeps_up_with_the_objects() {
    let mut s = both(&[10, 15], &[12, 18]);
    s.restart_object(0);
    s.name_object(0, "Trolley");
    s.settle();
    let empty = "Object B is now measured from its own first point, because Trolley has no \
                 points now.";
    assert_eq!(told(&s).as_deref(), Some(empty));
    s.remove_object(0);
    let removed = REMOVED.replace("Object A", "Trolley");
    assert_eq!(told(&s), Some(removed));
}

#[test]
fn moving_the_first_point_of_the_first_object_is_told_for_the_second() {
    let mut s = both(&[10, 15], &[12, 18]);
    s.choose_object(0);
    s.show(10);
    s.use_tool(Some(Tool::Mark));
    s.nudge(Point::new(1.0, 0.0));
    s.use_tool(None);
    assert_eq!(told(&s).as_deref(), Some(NEW));
    // The others of its points are no zero.
    s.show(15);
    s.remove_point();
    assert_eq!(told(&s), None);
}

#[test]
fn a_part_without_the_first_object_says_so() {
    let mut s = both(&[10, 15], &[12, 18]);
    let use_from = |s: &mut Session, start: usize| {
        let range = ClipRange {
            start,
            end: FRAMES - 1,
            step: 1.try_into().unwrap(),
        };
        s.edit("", |p| p.range = Some(range));
    };
    use_from(&mut s, 5);
    assert_eq!(told(&s), None);
    use_from(&mut s, 16);
    let without = "Object B is now measured from its own first point, because Object A has no \
                   points in the part you use.";
    assert_eq!(told(&s).as_deref(), Some(without));
}

#[test]
fn a_zero_that_the_student_placed_is_moved_by_no_object() {
    let mut s = both(&[10, 15], &[12, 18]);
    s.move_zero(Point::new(7.0, 8.0));
    assert_eq!(told(&s), None);
    s.settle();
    s.undo();
    assert_eq!(told(&s), None);
    s.redo();
    // Only the times still count from a first point.
    s.remove_object(0);
    let timed = "Object B is now timed from its own first point, because you removed Object A.";
    assert_eq!(told(&s).as_deref(), Some(timed));
}

#[test]
fn a_moment_that_the_student_chose_as_zero_is_moved_by_no_object() {
    let mut s = both(&[10, 15], &[12, 18]);
    s.edit("", |p| p.time_origin = Some(12.0 / RATE));
    assert_eq!(told(&s), None);
    s.undo();
    assert_eq!(told(&s), None);
    s.redo();
    // The places still count from a first point.
    s.remove_object(0);
    assert_eq!(told(&s).as_deref(), Some(REMOVED));
}

#[test]
fn one_object_is_never_told_where_it_is_measured_from() {
    let mut s = session();
    set_length(&mut s, "1");
    mark(&mut s, &[10, 15, 4], 0.0);
    s.show(4);
    s.remove_point();
    assert_eq!(told(&s), None);
    s.restart_object(0);
    mark(&mut s, &[3], 0.0);
    assert_eq!(told(&s), None);
}

/// The saved table has every moment in order, those before zero first.
#[test]
fn times_before_zero_are_drawn_and_saved() {
    let mut s = both(&[10, 15], &[4, 10, 15]);
    let times: Vec<f64> = s.graph().dots.iter().map(|dot| dot.time).collect();
    assert!((times[0] + 0.1).abs() < 1e-9, "{times:?}");
    assert!(times.is_sorted());
    assert_eq!(s.clock(4), "−0.100 s");
    s.show_time(-0.1);
    assert_eq!(s.frame(), 4);
    let table = s.table_to_save();
    let time = |row: usize| table.columns()[2].value(row).unwrap().value();
    let saved: Vec<f64> = (0..table.rows()).map(time).collect();
    assert_eq!(saved.len(), 3);
    assert!(
        (saved[0] + 0.1).abs() < 1e-9 && saved.is_sorted(),
        "{saved:?}"
    );
    s.set_curve(Some(Model::Line));
    s.set_stretch(Some((-0.1, 0.0)));
    let fitted = s.object().fit.unwrap().between;
    assert_eq!(fitted, Some((4.0 / RATE, 10.0 / RATE)));
}
