//! Tracking begins only with a circle that has been on show.

use super::*;
use crate::model::{Picture, Pictures};
use tracker_core::image::Yuv;
use tracker_core::project::Mark;
use tracker_core::track::{Guess, Object};

const HERE: Point = Point { x: 100.0, y: 100.0 };

fn at(x: f64, radius: f64) -> Object {
    object(Point::new(x, 100.0), radius)
}

/// With the pictures of the first frames there.
pub(super) fn ready() -> (Session, Pictures) {
    let mut s = session();
    set_length(&mut s, "1");
    let mut pictures = Pictures::default();
    pictures.next(&s);
    for frame in 0..10 {
        let image = Yuv::new(2, 2, vec![0; 6]).unwrap().into();
        pictures.add(Picture { frame, image }, 0);
    }
    (s, pictures)
}

/// The number of the look that begins now.
pub(super) fn look(s: &mut Session, pictures: &Pictures) -> Option<(u64, Point)> {
    s.next_look(pictures).map(|job| match job {
        Job::Look { request, at, .. } => (request, at),
        other => panic!("{other:?}"),
    })
}

/// A click in frame 5 that came before any circle, with this for an answer.
fn asked(guess: Guess) -> Session {
    let (mut s, pictures) = ready();
    s.show(5);
    s.click(5, HERE);
    let (request, place) = look(&mut s, &pictures).unwrap();
    assert_eq!(place, HERE);
    assert!(s.is_looking() && s.take_jobs().is_empty());
    s.looked(request, guess);
    assert!(!s.is_looking() && s.object().marks.is_empty());
    s
}

/// A click that could mean a board, the ball in front of it, or something beside them.
fn unclear() -> Session {
    asked(Guess::Unclear(vec![
        at(150.0, 80.0),
        at(100.0, 20.0),
        at(400.0, 20.0),
    ]))
}

fn followed(s: &mut Session) -> Vec<Circle> {
    let jobs = s.take_jobs().into_iter();
    jobs.filter_map(|job| match job {
        Job::Follow { circle, .. } => Some(circle),
        _ => None,
    })
    .collect()
}

#[test]
fn no_answer_to_a_click_begins_tracking() {
    let (ball, other) = (at(100.0, 20.0), at(200.0, 20.0));
    for (guess, aim, outline) in [
        (Guess::Clear(ball), Aim::Outline, Some(ball)),
        (Guess::Far(other), Aim::Outline, Some(other)),
        (Guess::Unclear(vec![ball]), Aim::Outline, Some(ball)),
        (Guess::Unclear(vec![other, ball]), Aim::Outline, Some(other)),
        (Guess::Nothing, Aim::Circle, None),
    ] {
        let mut s = asked(guess.clone());
        assert_eq!((s.aim(), s.frame()), (aim, 5), "{guess:?}");
        assert_eq!(s.offered(), outline);
        assert!(followed(&mut s).is_empty(), "{guess:?}");
    }
}

#[test]
fn only_a_sure_circle_is_on_show_under_the_pointer() {
    let ball = at(100.0, 20.0);
    for (guess, found) in [
        (Guess::Clear(ball), Some(ball)),
        (Guess::Far(ball), None),
        (Guess::Unclear(vec![ball]), None),
        (Guess::Nothing, None),
    ] {
        let (mut s, pictures) = ready();
        s.look_at(0, HERE);
        let (request, _) = look(&mut s, &pictures).unwrap();
        s.looked(request, guess);
        assert_eq!(s.found_here(), found);
        assert!(!s.is_asking());
        // Known already.
        s.look_at(0, HERE);
        assert!(look(&mut s, &pictures).is_none());
        s.look_away();
        assert_eq!(s.found_here(), None);
    }
}

#[test]
fn a_late_answer_shows_nothing_elsewhere() {
    let leave: [fn(&mut Session); 4] = [
        |s| s.look_at(0, Point::new(300.0, 100.0)),
        |s| s.look_away(),
        |s| {
            s.show(1);
            s.show(0);
        },
        |s| s.use_tool(Some(Tool::Mark)),
    ];
    for leave in leave {
        let (mut s, pictures) = ready();
        s.look_at(0, HERE);
        let (request, _) = look(&mut s, &pictures).unwrap();
        leave(&mut s);
        s.looked(request, Guess::Clear(at(100.0, 20.0)));
        assert!(s.found_here().is_none() && !s.is_asking());
    }
}

#[test]
fn a_slow_look_is_followed_by_the_newest_one_only() {
    let (mut s, pictures) = ready();
    s.look_at(0, HERE);
    let (first, _) = look(&mut s, &pictures).unwrap();
    for x in 1..20 {
        s.look_at(0, Point::new(100.0 + 10.0 * f64::from(x), 100.0));
        assert!(look(&mut s, &pictures).is_none());
    }
    s.looked(first, Guess::Clear(at(100.0, 20.0)));
    let (_, place) = look(&mut s, &pictures).unwrap();
    assert_eq!(place, Point::new(290.0, 100.0));
    assert!(look(&mut s, &pictures).is_none());
}

/// It is asked about then, though its look began as a rest of the pointer.
#[test]
fn a_click_waits_for_the_look_already_under_way() {
    let (mut s, pictures) = ready();
    s.look_at(0, HERE);
    let (request, _) = look(&mut s, &pictures).unwrap();
    s.click(0, HERE);
    assert!(look(&mut s, &pictures).is_none());
    s.looked(request, Guess::Clear(at(100.0, 20.0)));
    assert_eq!(s.aim(), Aim::Outline);
    // The pointer still rests there, and takes nothing away.
    s.look_away();
    assert_eq!(s.offered(), Some(at(100.0, 20.0)));
}

#[test]
fn a_click_says_yes_only_to_the_outline_on_show() {
    let (board, ball, beside) = (at(150.0, 80.0), at(100.0, 20.0), at(400.0, 20.0));
    for (x, tracked, shown) in [
        // In the ball as well, and nearer to its middle.
        (105.0, None, Some(ball)),
        (229.0, Some(board), None),
        // Just outside, as a hand that aims at the line itself may be.
        (250.0, Some(board), None),
        (410.0, None, Some(beside)),
        (426.0, None, Some(beside)),
        (428.0, None, None),
    ] {
        let mut s = unclear();
        let before = s.questions();
        s.click(5, Point::new(x, 100.0));
        let expected = Vec::from_iter(tracked.map(Circle::Found));
        assert_eq!(followed(&mut s), expected, "{x}");
        assert_eq!(s.offered(), shown, "{x}");
        // Anywhere else is a new question.
        assert_eq!(s.is_looking(), tracked.or(shown).is_none(), "{x}");
        // What was pressed before this is no answer any more, whatever came of it.
        assert!(s.questions() > before, "{x}");
    }
    let mut s = unclear();
    for next in [ball, beside, board, ball] {
        s.show_other_outline(true);
        assert_eq!(s.offered(), Some(next));
    }
    s.show_other_outline(false);
    assert_eq!(s.offered(), Some(board));
    s.show_other_outline(true);
    s.click(5, HERE);
    assert_eq!(followed(&mut s), [Circle::Found(ball)]);
}

#[test]
fn a_click_in_several_outlines_only_asks_about_the_one_with_the_nearest_middle() {
    let (board, ball) = (at(150.0, 80.0), at(100.0, 20.0));
    let (low, mark, glint) = (at(140.0, 20.0), at(108.0, 6.0), at(104.0, 5.0));
    for (all, x, meant) in [
        (vec![board, ball], 105.0, ball),
        // It is on show already, and is asked about all the same.
        (vec![ball, board], 105.0, ball),
        (vec![low, board], 148.0, board),
        // A reflection on the ball.
        (vec![glint, ball], 101.0, ball),
        (vec![ball, glint], 101.0, ball),
        (vec![board, ball, mark], 103.0, ball),
        (vec![board, ball, mark], 107.0, mark),
    ] {
        let when = format!("{x} in {all:?}");
        let mut s = asked(Guess::Unclear(all));
        let before = s.questions();
        s.click(5, Point::new(x, 100.0));
        assert!(followed(&mut s).is_empty(), "{when}");
        assert_eq!(s.offered(), Some(meant), "{when}");
        assert!(s.is_chosen() && s.questions() > before, "{when}");
        s.click(5, Point::new(x, 100.0));
        assert_eq!(followed(&mut s), [Circle::Found(meant)], "{when}");
    }
}

/// Or the window would turn back again and again.
#[test]
fn an_outline_that_was_turned_to_is_not_turned_away_from() {
    let (board, ball) = (at(150.0, 80.0), at(100.0, 20.0));
    let ways: [fn(&mut Session); 2] = [
        |s| s.show_other_outline(true),
        // Where only the board is.
        |s| s.click(5, Point::new(200.0, 100.0)),
    ];
    for turn in ways {
        let mut s = asked(Guess::Unclear(vec![ball, board]));
        turn(&mut s);
        assert!(followed(&mut s).is_empty());
        assert_eq!(s.offered(), Some(board));
        // Enter with the cross there comes to the same.
        s.click(5, Point::new(105.0, 100.0));
        assert_eq!(followed(&mut s), [Circle::Found(board)]);
    }
}

#[test]
fn a_question_waits_in_its_own_frame() {
    let mut s = unclear();
    s.show(6);
    assert_eq!(s.aim(), Aim::Object(Tool::Follow));
    s.show(5);
    assert_eq!(s.aim(), Aim::Outline);
    s.undo();
    assert_eq!(s.aim(), Aim::Object(Tool::Follow));
    assert!(s.is_done(Step::Length));
}

#[test]
fn a_circle_is_drawn_from_its_middle_to_its_edge() {
    let mut s = unclear();
    s.draw_outline();
    assert_eq!(s.aim(), Aim::Circle);
    s.draw_circle(HERE, Point::new(103.0, 104.0));
    // Undo takes back the circle first.
    s.undo();
    assert!(s.circle().is_none() && s.aim() == Aim::Circle);
    s.draw_circle(HERE, Point::new(103.0, 104.0));
    assert_eq!(s.circle(), Some((HERE, 5.0)));
    s.finish_circle(5);
    let (centre, radius) = (HERE, 5.0);
    assert_eq!(followed(&mut s), [Circle::Drawn { centre, radius }]);
    // One that cannot be followed is asked for again.
    s.follow_ended();
    assert!(s.aim() == Aim::Circle && s.is_stuck());
}

#[test]
fn a_circle_half_drawn_does_not_go_to_another_frame() {
    let mut s = unclear();
    s.draw_circle(HERE, Point::new(103.0, 104.0));
    s.show(6);
    assert!(!s.is_drawing());
    s.finish_circle(6);
    assert!(followed(&mut s).is_empty());
}

/// Tracked, with a place put by hand in the frame that will be clicked.
fn with_work() -> Session {
    let mut s = lost();
    s.use_tool(Some(Tool::Mark));
    s.click(10, Point::new(9.0, 9.0));
    s.use_tool(Some(Tool::Follow));
    s
}

/// Say yes in frame 10, and find nothing after it.
fn lose_at_once(s: &mut Session, circle: Circle, end: fn(&mut Session)) {
    s.track(10, circle);
    let run = started(s);
    s.follow_step(&step(10, Ok(tracked(10, 10, run))));
    for frame in 11..15 {
        missed(s, frame, Miss::Unlike);
    }
    end(s);
}

#[test]
fn all_is_as_before_the_click_when_nothing_was_followed() {
    let ends: [fn(&mut Session); 2] = [Session::follow_ended, Session::stop];
    for end in ends {
        let mut s = with_work();
        // No place from the click on is to check any more, which takes the reason away.
        s.edit("", |p| p.objects[0].hard_to_follow = true);
        let before = s.object().clone();
        assert!(before.marks.range(11..).count() > 5 && before.marks[&10].run.is_none());
        lose_at_once(&mut s, circle(place(10)), end);
        assert_eq!(*s.object(), before);
        assert_eq!((s.aim(), s.frame()), (Aim::Circle, 10));
        assert!(s.was_lost_at_once() && !s.is_stuck() && !s.has_stopped());
        assert_eq!(s.circle(), Some((place(10), 12.0)));

        // The point comes back, and then what was there before it.
        s.undo();
        assert!(s.object().marks[&10].is_click());
        assert!(s.object().marks.range(11..).next().is_none());
        assert!(!s.is_asking());
        s.undo();
        assert_eq!(*s.object(), before);
    }
}

#[test]
fn a_drawn_circle_that_leads_nowhere_makes_marking_by_hand_the_thing_to_do() {
    let mut s = with_work();
    let (centre, radius) = (place(10), 12.0);
    lose_at_once(
        &mut s,
        Circle::Drawn { centre, radius },
        Session::follow_ended,
    );
    assert!(s.was_lost_at_once() && s.is_stuck());
}

#[test]
fn the_first_click_of_all_leaves_nothing_behind_either() {
    let mut s = session();
    set_length(&mut s, "1");
    lose_at_once(&mut s, circle(place(10)), Session::follow_ended);
    assert!(frames(&s).is_empty() && s.object().missed.is_empty());
    assert_eq!((s.step(), s.aim()), (Step::Object, Aim::Circle));
    // Leaving the question without an answer changes nothing.
    s.use_tool(Some(Tool::Follow));
    assert!(!s.is_asking() && frames(&s).is_empty());
}

/// Places put by hand hide the ones that were found there.
#[test]
fn a_run_that_found_the_object_under_places_put_by_hand_is_kept() {
    let mut s = session();
    set_length(&mut s, "1");
    s.use_tool(Some(Tool::Mark));
    s.click(1, place(1));
    s.use_tool(Some(Tool::Follow));
    follow(&mut s, 0, 2);
    for frame in 2..5 {
        missed(&mut s, frame, Miss::Unlike);
    }
    s.follow_ended();
    assert!(!s.was_lost_at_once() && s.has_stopped());
    assert_eq!(frames(&s), [0, 1]);
}

#[test]
fn a_new_size_that_leads_nowhere_loses_no_points() {
    let mut s = finished();
    let before = s.object().clone();
    s.show(7);
    s.resize(18.0);
    s.use_size();
    let run = started(&mut s);
    s.follow_step(&step(0, Ok(tracked(0, 0, run))));
    missed(&mut s, 1, Miss::Unlike);
    s.follow_ended();
    assert_eq!(*s.object(), before);
    assert!(s.was_lost_at_once());
}

/// The mark lands where the user put it, and marking goes on from there.
#[test]
fn marking_by_hand_during_a_run_that_leads_nowhere_keeps_its_own_frame() {
    let mut s = session();
    set_length(&mut s, "1");
    s.track(0, circle(place(0)));
    let run = started(&mut s);
    s.follow_step(&step(0, Ok(tracked(0, 0, run))));
    missed(&mut s, 1, Miss::Unlike);
    s.use_tool(Some(Tool::Mark));
    s.click(4, place(4));
    assert_eq!(frames(&s), [4]);
    assert_eq!(s.aim(), Aim::Object(Tool::Mark));
    assert!(s.frame() > 4 && !s.is_asking());
}

#[test]
fn the_place_that_was_clicked_can_be_kept_by_hand() {
    let mut s = session();
    set_length(&mut s, "1");
    lose_at_once(&mut s, circle(place(10)), Session::follow_ended);
    s.mark_by_hand();
    let mark = s.object().marks[&10];
    assert_eq!((frames(&s), mark.pixel), (vec![10], place(10)));
    // It is as sure as any other place put by hand.
    assert_eq!(mark, Mark::by_hand(s.clip.time(10), place(10), mark.radius));
    assert_eq!(s.aim(), Aim::Object(Tool::Mark));
    assert_eq!(s.frame(), 10 + s.every());
    s.undo();
    assert!(frames(&s).is_empty());
}

#[test]
fn a_click_elsewhere_after_a_loss_puts_the_point_there() {
    let mut s = session();
    set_length(&mut s, "1");
    lose_at_once(
        &mut s,
        circle(Point::new(500.0, 300.0)),
        Session::follow_ended,
    );
    s.click(10, place(10));
    assert_eq!(s.object().marks[&10].pixel, place(10));
    assert_eq!((frames(&s).len(), s.aim()), (1, Aim::Object(Tool::Mark)));
}
