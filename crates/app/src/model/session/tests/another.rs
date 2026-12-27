//! What the next clip takes over, and that nothing else ever does.

use super::*;
use crate::model::testing::opened;
use crate::model::{Clip, Desk, Engine, News, Pictures, Request};
use std::collections::VecDeque;
use tracker_core::analysis::Distance;
use tracker_core::calibration::Scale;
use tracker_core::geom::Measured;

const KEY: &str = "lamp";

#[derive(Default)]
struct Fake(VecDeque<News>);

impl Engine for Fake {
    fn start(&mut self, _: Job) {}

    fn news(&mut self) -> Option<News> {
        self.0.pop_front()
    }
}

/// A clip that is measured, with everything set that can come along.
fn first() -> Session {
    let mut opened = opened();
    opened.project.objects.push(TrackedObject {
        mass: Some(Measured::new(0.2, 0.01)),
        ..TrackedObject::new("Ball")
    });
    let mut s = Session::new(opened);
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    s.length_text = "30".into();
    s.length_unit = Unit::Centimetres;
    s.set_length();
    follow(&mut s, 0, FRAMES);
    s.follow_ended();
    s.caught_up();
    s.set_curve(Some(Model::Parabola));
    s.set_stretch(Some((0.1, 0.5)));
    s.move_zero(Point::new(20.0, 30.0));
    s.turn_axes(0.1);
    s.set_window(9);
    s.settle();
    s
}

fn next_of(first: &mut Session, opened: Opened) -> Session {
    first.ask_for_another(KEY, &vec![1, 2]).unwrap();
    first.take_another().unwrap().begin(opened)
}

/// Another tool's list would be gone for good.
#[test]
fn what_other_tools_give_comes_along_and_nothing_else_does() {
    let mut first = first();
    first.set_part("lost", "test", &vec![7]).unwrap();
    // Without a next clip there is nothing to give it to.
    first.take_along("bell", &vec![3]);
    assert_eq!(first.take_going_on(), None);

    first.ask_for_another(KEY, &vec![1, 2]).unwrap();
    assert_eq!(first.take_going_on(), Some((KEY.to_owned(), false)));
    assert_eq!(first.take_going_on(), None, "told once");
    first.take_along("bell", &vec![3]);
    let next = first.take_another().unwrap().begin(opened());
    let part = |key: &str| next.part::<Vec<i32>>(key).unwrap();
    assert_eq!(part(KEY), [1, 2]);
    assert_eq!(part("bell"), [3]);
    assert_eq!(part("lost"), [0; 0]);
}

/// A clip of another size and speed, as from another phone.
fn other_phone() -> Opened {
    let mut opened = opened();
    (opened.clip.width, opened.clip.height) = (480, 640);
    (opened.project.clip.width, opened.project.clip.height) = (480, 640);
    opened.project.clip.rate *= 4.0;
    opened
}

#[test]
fn the_next_clip_starts_with_the_same_settings_but_no_length() {
    let mut first = first();
    let before = first.project().clone();
    let next = next_of(&mut first, opened());
    assert_eq!(first.project(), &before);

    let project = next.project();
    // The camera may have moved, so nothing is in metres until somebody has looked.
    assert_eq!(project.calibration.scale, None);
    assert_eq!((next.step(), next.is_drafting()), (Step::Length, true));
    assert_eq!(next.line(), first.line());
    assert_eq!(
        (next.length_text.as_str(), next.length_unit),
        ("30", Unit::Centimetres)
    );
    assert_eq!(next.carried().unwrap().0, "Does this line still fit?");

    assert_eq!(project.calibration.origin, before.calibration.origin);
    assert_eq!(project.calibration.angle, before.calibration.angle);
    assert_eq!((project.window, project.objects.len()), (9, 1));
    let (object, old) = (next.object(), first.object());
    assert_eq!((&object.name, object.mass), (&old.name, old.mass));
    assert!(object.marks.is_empty());
    let fit = object.fit.unwrap();
    assert_eq!((fit.model, fit.between), (Model::Parabola, None));
    assert_eq!(next.part::<Vec<i32>>(KEY).unwrap(), [1, 2]);
    // What came along would be lost without a word if this could just be closed.
    assert!(next.is_unsaved() && next.can_undo() == Some("line"));
}

#[test]
fn the_line_counts_once_it_is_confirmed() {
    let mut first = first();
    let mut next = next_of(&mut first, opened());
    next.set_length();
    let scale = |s: &Session| s.project().calibration.scale;
    assert!(scale(&next).is_some());
    assert_eq!(scale(&next), scale(&first));
    assert_eq!(next.step(), Step::Object);
    // It is this clip's own from now on.
    next.go_to(Step::Length);
    assert_eq!(next.carried(), None);
}

/// A "yes" would hide that the camera or the line is somewhere else now.
#[test]
fn how_far_away_the_line_was_is_asked_again() {
    let (line, motion) = (2.5, 2.0);
    for said in [Distance::Same, Distance::Other { line, motion }] {
        let mut first = first();
        first.set_distance(said).unwrap();
        first.settle();
        let mut next = next_of(&mut first, opened());
        assert_eq!(next.distance(), Distance::Unknown);
        next.move_end(End::Second, Point::new(50.0, 210.0));
        next.set_length();
        assert_eq!(next.distance(), Distance::Unknown);
        assert_eq!(next.project().distance_doubt(), None);
        assert_eq!(first.distance(), said);
    }
}

/// The motion is at other times in another clip.
#[test]
fn the_part_used_and_time_zero_stay_with_their_clip() {
    let mut first = first();
    first.show(12);
    first.start_here();
    first.show(40);
    first.end_here();
    first.show(20);
    first.time_zero_here();
    assert!(first.is_trimmed() && first.has_own_time_zero());
    let next = next_of(&mut first, opened());
    assert_eq!(next.used_part(), (0, FRAMES - 1));
    assert!(!next.is_trimmed() && !next.has_own_time_zero());
    assert_eq!(
        (first.used_part(), first.time_zero_frame()),
        ((12, 40), Some(20))
    );
}

#[test]
fn a_line_drawn_afresh_is_not_said_to_be_the_last_one() {
    let mut first = first();
    // The camera has moved, and the axes of the last clip are still there.
    let said = |first: &mut Session| {
        let mut next = next_of(first, opened());
        for x in [50.0, 90.0] {
            next.draw_line(Point::new(10.0, 10.0), Point::new(x, 10.0));
        }
        let said = next.carried().map(|(title, hint)| (title.to_owned(), hint));
        next.set_length();
        assert_eq!(next.carried(), None);
        said
    };
    let (title, hint) = said(&mut first).unwrap();
    assert_eq!(title, "How long is it really?");
    assert!(hint.starts_with("The axes are from the last clip."));
    first.set_filmed_at(Some(240.0));
    let (_, hint) = said(&mut first).unwrap();
    assert!(hint.starts_with("The axes and filming speed are"));
    let mut plain = Session::new(opened());
    set_length(&mut plain, "1");
    assert_eq!(said(&mut plain), None);
    plain.set_filmed_at(Some(240.0));
    let (_, hint) = said(&mut plain).unwrap();
    assert_eq!(hint, "The filming speed is from the last clip.");

    let mut next = next_of(&mut first, opened());
    next.undo();
    assert_eq!((next.line(), next.carried()), (None, None));
}

/// The same place in the picture is another place there.
#[test]
fn a_clip_of_another_size_gets_no_line_and_no_axes() {
    let mut first = first();
    let mut opened = opened();
    opened.clip = Clip {
        width: 480,
        height: 640,
        ..opened.clip
    };
    (opened.project.clip.width, opened.project.clip.height) = (480, 640);
    let before = opened.project.calibration.clone();
    let next = next_of(&mut first, opened);
    assert_eq!(next.line(), None);
    assert_eq!(next.project().calibration, before);
    assert_eq!(next.length_text, "30");
    assert!(next.carried().unwrap().0.contains("Draw the line again"));
}

/// Not everything fits a wrong clip, and what it had to drop must not be missing
/// without a word in the right one.
#[test]
fn a_wrong_clip_in_between_changes_nothing() {
    let mut first = first();
    first.set_filmed_at(Some(240.0));
    first.settle();
    let straight = next_of(&mut first, opened());
    let mut wrong = next_of(&mut first, other_phone());
    assert_eq!((wrong.line(), wrong.project().filmed_at), (None, None));
    wrong.ask_for_one_instead(KEY, &vec![1, 2]).unwrap();
    let right = wrong.take_another().unwrap().begin(opened());
    assert_eq!(right.project(), straight.project());
    assert_eq!(right.line(), first.line());
    assert_eq!(right.length_text, "30");
    assert_eq!(right.carried(), straight.carried());
}

/// A project that was closed before its line was confirmed.
#[test]
fn a_line_that_was_never_confirmed_still_comes_along() {
    let mut s = Session::new(opened());
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    s.length_text = "30".into();
    s.length_unit = Unit::Centimetres;
    s.ask_for_one_instead(KEY, &vec![1, 2]).unwrap();
    let next = s.take_another().unwrap().begin(opened());
    assert_eq!((next.line(), next.is_drafting()), (s.line(), true));
    assert_eq!(
        (next.length_text.as_str(), next.length_unit),
        ("30", Unit::Centimetres)
    );
    assert!(next.carried().is_some());
}

#[test]
fn slow_motion_comes_along_only_at_the_same_frame_rate_and_is_asked_about() {
    let mut first = first();
    first.set_filmed_at(Some(240.0));
    first.settle();
    let next = next_of(&mut first, opened());
    assert_eq!(next.project().filmed_at, Some(240.0));
    assert!(next.carried().unwrap().0.contains("240 frames a second"));

    let mut faster = opened();
    faster.project.clip.rate *= 4.0;
    let next = next_of(&mut first, faster);
    assert_eq!(next.project().filmed_at, None);
    let lost = |next: &Session| next.carried().unwrap().0.to_lowercase();
    assert!(lost(&next).contains("set slow motion again"));
}

/// Times go wrong without a length as well.
#[test]
fn what_matters_is_asked_when_there_was_no_length() {
    let mut first = Session::new(opened());
    first.skip_length();
    assert_eq!(next_of(&mut first, opened()).carried(), None);
    first.set_filmed_at(Some(240.0));
    first.settle();
    let next = next_of(&mut first, opened());
    assert_eq!(
        next.carried().unwrap().0,
        "Was this filmed at 240 frames a second too?"
    );
    // A frame every few seconds, as of a plant that grows.
    first.set_filmed_at(Some(0.4));
    first.settle();
    let next = next_of(&mut first, opened());
    let asked = next.carried().unwrap().0;
    assert_eq!(asked, "Was this filmed at 0.4 frames a second too?");
    let mut faster = opened();
    faster.project.clip.rate *= 4.0;
    let next = next_of(&mut first, faster);
    assert_eq!(
        next.carried().unwrap().0,
        "Set slow motion again for this clip."
    );
}

/// A tilt that was right for one camera gives a level clip an acceleration sideways, and
/// its curve fits as well as before.
#[test]
fn axes_never_come_along_without_a_word() {
    let speaks = |next: &Session| {
        let (title, hint) = next.carried().unwrap();
        assert_eq!(next.project().calibration.angle, 0.1);
        assert!(
            hint.contains("axes") && hint.contains("graph step"),
            "{hint}"
        );
        title.to_owned()
    };
    let mut with_line = first();
    let next = next_of(&mut with_line, opened());
    assert_eq!(speaks(&next), "Does this line still fit?");
    assert_eq!(
        next.carried().unwrap().1,
        "The line and axes are from the last clip. Check the axes on the graph step too."
    );

    // A scale that is no line cannot come along.
    let mut opened_first = opened();
    let corner = |x, y| Point::new(x, y);
    opened_first.project.calibration.scale = Some(Scale::Rectangle {
        corners: [
            corner(50.0, 200.0),
            corner(150.0, 200.0),
            corner(150.0, 100.0),
            corner(50.0, 100.0),
        ],
        width: 1.0,
        height: 1.0,
    });
    opened_first.project.calibration.angle = 0.1;
    let with_rectangle = opened_first.project.calibration.clone();
    let next = next_of(&mut Session::new(opened_first), opened());
    let (title, hint) = next.carried().unwrap();
    assert_eq!(title, "Set the scale again for this clip.");
    assert!(hint.contains("Place the rectangle again"), "{hint}");
    // They counted from the bottom of the rectangle.
    assert_eq!(next.project().calibration.angle, 0.0);

    // A zero that was placed by hand does come along, and that is said too.
    let mut opened_first = opened();
    opened_first.project.calibration = with_rectangle.clone();
    opened_first.project.calibration.origin = Some(corner(60.0, 90.0));
    let mut zeroed = Session::new(opened_first);
    let next = next_of(&mut zeroed, opened());
    assert!(next.project().calibration.origin.is_some());
    let hint = next.carried().unwrap().1;
    for said in [
        "Place the rectangle again",
        "zero point is from the last clip",
    ] {
        assert!(hint.contains(said), "{hint}");
    }
    let next = next_of(&mut zeroed, other_phone());
    assert_eq!(next.project().calibration.origin, None);
    let hint = next.carried().unwrap().1;
    assert!(hint.contains("and the zero point"), "{hint}");
    let mut opened_first = opened();
    opened_first.project.calibration = with_rectangle;
    opened_first.project.calibration.lens.bulge = -0.1;
    let mut bent = Session::new(opened_first);
    for (clip, lens) in [
        (opened(), "from the last clip"),
        (other_phone(), "correct the lens"),
    ] {
        let next = next_of(&mut bent, clip);
        let hint = next.carried().unwrap().1;
        assert!(
            hint.contains("Place the rectangle") && hint.contains(lens),
            "{hint}"
        );
    }

    let mut without = Session::new(opened());
    without.skip_length();
    without.turn_axes(0.1);
    let next = next_of(&mut without, opened());
    assert_eq!(speaks(&next), "Do the axes still fit?");
    without.set_filmed_at(Some(240.0));
    let next = next_of(&mut without, opened());
    assert!(speaks(&next).contains("240 frames a second"));

    // Another zoom bends the picture in another way.
    let mut bent = opened();
    bent.project.calibration.lens.bulge = -0.1;
    let mut bent = Session::new(bent);
    set_length(&mut bent, "1");
    let next = next_of(&mut bent, opened());
    assert!(
        next.carried()
            .unwrap()
            .1
            .contains("The lens correction is from the last clip.")
    );
    assert_eq!(next.project().calibration.lens.bulge, -0.1);
    let next = next_of(&mut bent, other_phone());
    assert!(next.carried().unwrap().1.contains("Correct the lens again"));
    assert_eq!(next.project().calibration.lens.bulge, 0.0);

    // Axes that nobody has placed are put afresh in each clip.
    let mut plain = Session::new(opened());
    set_length(&mut plain, "1");
    let next = next_of(&mut plain, opened());
    assert!(!next.carried().unwrap().1.contains("axes"));
}

fn open(desk: &mut Desk, engine: &mut Fake) {
    engine.0.push_back(News::Opened(Box::new(opened())));
    desk.exchange(engine, &mut Pictures::default());
}

/// A desk whose tool has just asked for the next clip.
fn asking() -> (Desk, Fake) {
    let (mut desk, mut engine) = (Desk::default(), Fake::default());
    open(&mut desk, &mut engine);
    let session = desk.session_mut().unwrap();
    set_length(session, "1");
    session.ask_for_another(KEY, &vec![1, 2]).unwrap();
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.take_requests(), [Request::AskForAnother]);
    assert!(!Request::AskForAnother.is_to_save());
    (desk, engine)
}

fn came_along(desk: &Desk) -> bool {
    let session = desk.session().unwrap();
    session.is_drafting() && !session.part::<Vec<i32>>(KEY).unwrap().is_empty()
}

#[test]
fn the_clip_chosen_for_it_takes_over_the_settings() {
    let (mut desk, mut engine) = asking();
    desk.open_another("second.mp4".into());
    // The first clip has not been saved.
    assert!(desk.leaving().is_some());
    desk.leave_without_saving();
    open(&mut desk, &mut engine);
    assert!(came_along(&desk));
    assert!(!desk.may_quit());
    // Only once.
    desk.open_file("third.mp4".into());
    desk.leave_without_saving();
    open(&mut desk, &mut engine);
    assert!(!came_along(&desk));
}

/// The question about unsaved work says what happens to the run, and only then.
#[test]
fn it_is_said_what_the_next_run_leaves_behind() {
    let (mut desk, mut engine) = asking();
    assert_eq!(desk.leaves_behind(), None);
    desk.open_another("second.mp4".into());
    let lost = desk.leaves_behind().unwrap();
    assert!(lost.contains("Its numbers stay in the list"), "{lost}");
    desk.stay();
    // The choice is still waiting, but this is something else.
    desk.quit();
    assert!(desk.leaving().is_some());
    assert_eq!(desk.leaves_behind(), None);
    desk.stay();
    desk.open_file("other.mp4".into());
    assert_eq!(desk.leaves_behind(), None);
    desk.stay();

    let session = desk.session_mut().unwrap();
    session.ask_for_one_instead(KEY, &vec![1, 2]).unwrap();
    desk.exchange(&mut engine, &mut Pictures::default());
    desk.open_another("second.mp4".into());
    let lost = desk.leaves_behind().unwrap();
    assert_eq!(
        lost,
        "If you open the next clip now, what you did on this clip is lost. The runs before it are kept."
    );
    // With a file of its own, only what is new is lost.
    desk.session_mut().unwrap().file = Some("first.motion".into());
    assert_eq!(desk.leaves_behind(), None);
}

#[test]
fn a_clip_opened_in_any_other_way_takes_over_nothing() {
    let others: [fn(&mut Desk); 2] = [|desk| desk.open_file("other.mp4".into()), Desk::open_sample];
    for other in others {
        let (mut desk, mut engine) = asking();
        // The dialog was closed without a choice.
        desk.nothing_chosen();
        other(&mut desk);
        desk.leave_without_saving();
        open(&mut desk, &mut engine);
        assert!(!came_along(&desk));
        // An answer that comes too late opens nothing.
        desk.open_another("second.mp4".into());
        assert!(desk.busy().is_none() && desk.problem.is_some());
    }
}

/// It has a length and points of its own, which must stay as they are.
#[test]
fn a_project_that_opens_instead_keeps_its_own_settings() {
    let (mut desk, mut engine) = asking();
    desk.open_another("second.mp4".into());
    desk.leave_without_saving();
    let project = Opened {
        file: Some("old.motion".into()),
        ..opened()
    };
    let before = project.project.clone();
    engine.0.push_back(News::Opened(Box::new(project)));
    desk.exchange(&mut engine, &mut Pictures::default());
    let session = desk.session().unwrap();
    assert!(!session.is_drafting() && !session.is_unsaved());
    assert_eq!(session.project().tools, before.tools);
}

/// Work that was left behind has no file yet, but it is no new clip either.
#[test]
fn recovered_work_keeps_its_own_settings() {
    let (mut desk, mut engine) = asking();
    desk.open_another("second.mp4".into());
    desk.leave_without_saving();
    let work = Opened {
        recovered: Some(4),
        ..opened()
    };
    let before = work.project.clone();
    engine.0.push_back(News::Opened(Box::new(work)));
    desk.exchange(&mut engine, &mut Pictures::default());
    let session = desk.session().unwrap();
    assert!(!session.is_drafting() && session.carried().is_none());
    assert_eq!(session.project().tools, before.tools);
}

/// The core refuses marks without their line, so the next clip would have no graph.
#[test]
fn marks_along_a_ruler_stay_with_their_line() {
    let mut opened_first = opened();
    let marks: Vec<Point> = (0..15)
        .map(|k| Point::new(40.0 + 40.0 * f64::from(k), 420.0))
        .collect();
    let marked = opened_first.project.calibration.with_marks(&marks, 0.1);
    opened_first.project.calibration = marked.unwrap().calibration;
    assert_eq!(opened_first.project.calibration.marks_between.len(), 13);
    let next = next_of(&mut Session::new(opened_first), opened());
    assert!(next.project().calibration.marks_between.is_empty());
    assert_eq!(next.line(), Some((marks[0], marks[14])));
    assert!(next.project().analyse(next.object()).is_ok());
}

#[test]
fn a_project_is_not_a_run() {
    let (mut desk, _) = asking();
    desk.open_another("old.motion".into());
    assert!(desk.busy().is_none() && desk.leaving().is_none());
    assert!(desk.problem.unwrap().contains("Choose the video"));
}
