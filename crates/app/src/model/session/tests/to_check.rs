use super::*;
use crate::model::testing::followed;
use tracker_core::project::FAST;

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
    s.confirm();
    assert!(s.check_after(15) && s.frame() == 16);
    // One click puts it right and goes on to the next one, however far apart points
    // by hand usually are.
    s.use_tool(Some(Tool::Mark));
    s.click(16, place(17));
    assert_eq!((s.to_check(), s.frame()), (all[2..].to_vec(), 17));
    s.remove_point();
    assert!(!frames(&s).contains(&17));
    assert!(s.check_after(17) && s.frame() == 18);
    s.confirm();
    // Whatever is on show, only that place can be confirmed.
    s.show(3);
    s.confirm();
    assert_eq!(s.to_check(), all[4..]);
    assert!(s.check_after(3) && s.frame() == 19);
    s.confirm();
    assert!(!s.check_after(19) && s.to_check().is_empty());
    for left in (1..5).rev() {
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
    while s.check_after(0) {
        s.confirm();
    }
    assert!(!warns(&s) && marked(&s) == 0);
}

#[test]
fn nothing_is_confirmed_while_more_may_come() {
    let mut s = session();
    s.skip_length();
    let run = follow(&mut s, 0, 20);
    missed(&mut s, 20, Miss::Unlike);
    let doubted = s.to_check();
    s.show(doubted[0]);
    s.confirm();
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

#[test]
fn a_long_run_in_doubt_can_be_marked_by_hand_and_brought_back() {
    let mut s = followed(1..2);
    let before = s.object().marks.clone();
    let doubted: Vec<usize> = (2..FRAMES).collect();
    assert_eq!(s.to_check(), doubted);
    // From the place on show, so that those before it stay to be checked.
    s.show(10);
    s.mark_to_check();
    assert_eq!(s.to_check(), doubted[..8]);
    assert_eq!((s.frame(), s.aim()), (10, Aim::Object(Tool::Mark)));
    s.click(10, place(10));
    assert!(s.frame() > 10 && s.object().marks[&10].run.is_none());
    s.undo();
    s.undo();
    assert_eq!((s.to_check(), &s.object().marks), (doubted, &before));
    // Nowhere else, as nobody has said there which are wrong.
    s.show(0);
    s.mark_to_check();
    assert_eq!((&s.object().marks, s.frame()), (&before, 0));
    // From the first one, and then only the click is left.
    s.show(2);
    s.mark_to_check();
    assert_eq!((frames(&s), s.frame()), (vec![0], 2));
    s.undo();
    assert_eq!(s.object().marks, before);
}

/// Most falls that are right move this fast too, so it may not look like a fault.
#[test]
fn a_fast_object_gets_advice_and_a_lost_one_a_warning() {
    let mut s = followed(1..2);
    s.edit("", |p| {
        let object = &mut p.objects[0];
        object.hard_to_follow = true;
        object.was_lost = false;
    });
    s.set_curve(Some(Model::Line));
    s.show(0);
    let advice = |s: &Session| s.remarks().into_iter().find(|remark| remark.is_advice);
    let told = advice(&s).unwrap();
    assert!(
        !told.is_warning
            && told
                .text
                .starts_with(&format!("Note: {FAST} The curve uses"))
    );
    assert!(s.is_check_advice() && s.about_to_check() == FAST);
    assert!(
        !s.warnings()
            .iter()
            .any(|text| text.contains("for its size"))
    );
    // The other reason leads as soon as there is one.
    s.edit("", |p| p.objects[0].was_lost = true);
    assert!(advice(&s).is_none() && !s.is_check_advice());
    let first = &s.remarks()[0];
    assert!(
        first.is_warning
            && first
                .text
                .starts_with("The object was lost, and it moved fast")
    );
}

/// Whatever the user does in the frames where it was lost, those before them are in doubt.
#[test]
fn a_loss_is_still_a_warning_once_the_user_goes_on() {
    let ways: [fn(&mut Session); 3] = [
        |s| {
            follow(s, 20, 40);
            s.follow_ended();
        },
        |s| {
            s.show(20);
            s.went_wrong_here();
        },
        |s| {
            s.use_tool(Some(Tool::Mark));
            for frame in 20..30 {
                s.show(frame);
                s.click(frame, place(frame));
            }
        },
    ];
    for (k, go_on) in ways.into_iter().enumerate() {
        let mut s = lost();
        s.edit("", |p| p.objects[0].hard_to_follow = true);
        assert!(!s.is_check_advice());
        go_on(&mut s);
        assert!(s.object().missed.is_empty(), "{k}");
        assert!(!s.is_check_advice() && s.to_check().contains(&19), "{k}");
    }
}

/// One that only moved fast is told as calmly, but in sight, when another is chosen.
#[test]
fn advice_on_another_object_has_its_name() {
    let mut s = lost();
    s.finish();
    s.set_curve(Some(Model::Parabola));
    s.edit("", |p| {
        p.objects[0].hard_to_follow = true;
        p.objects[0].was_lost = false;
    });
    s.add_object();
    s.use_tool(Some(Tool::Mark));
    s.set_every(1);
    for frame in 0..5 {
        s.click(frame, place(frame) + Point::new(200.0, 0.0));
    }
    s.use_tool(None);
    let named = format!("Object A: {FAST} The curve uses");
    let told = s.remarks();
    let advice = |r: &Remark| r.is_advice && r.text.starts_with(&format!("Note: {named}"));
    assert!(told.iter().any(advice), "{told:?}");
    assert!(!s.warnings().iter().any(|w| w.contains(FAST)));
    s.edit("", |p| p.objects[0].was_lost = true);
    assert!(
        s.warnings()
            .iter()
            .any(|w| w.contains("Object A: The object was lost"))
    );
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
    // At this speed any of them may be wrong.
    let order = [
        "The curve uses 46 unchecked places",
        "For the period of the swing",
        "The curve misses",
    ];
    assert!(warnings.len() >= order.len(), "{warnings:?}");
    for (warning, words) in warnings.iter().zip(order) {
        assert!(warning.contains(words), "{warnings:?}");
    }
}
