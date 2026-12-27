//! What is saved of a collision and how the steps are read, without a window.

use super::super::model::Guide;
use super::model::*;
use crate::model::testing::{FRAMES, RATE, opened};
use crate::model::{Opened, Session};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Measured, Point};
use tracker_core::practicals::momentum::{Answer, KEY, Moment};
use tracker_core::project::{Mark, Project, TrackedObject};

/// These meet between frames 29 and 30, with 0.2 kg and 0.3 kg.
fn place(which: usize, frame: usize) -> Point {
    let time = (frame as f64 - 29.5) / RATE;
    let speeds = if time < 0.0 {
        [1.0, -0.4]
    } else {
        [-0.512, 0.608]
    };
    let start = [350.0, 410.0][which];
    Point::new(start + 300.0 * speeds[which] * time, 260.0)
}

fn project() -> Project {
    let mut project = opened().project;
    for (which, name) in ["Red", "Green"].into_iter().enumerate() {
        let mut object = TrackedObject::new(name);
        for frame in 0..FRAMES {
            let mark = Mark::by_hand(frame as f64 / RATE, place(which, frame), 14.0);
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
    }
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(100.0, 400.0),
        b: Point::new(400.0, 400.0),
        length: 1.0,
    });
    project.calibration.unit = "m".into();
    project
}

fn open(project: Project) -> Session {
    let mut session = Session::new(Opened {
        project,
        ..opened()
    });
    Guide::choose(&mut session, Some(KEY)).unwrap();
    session
}

fn weigh(session: &mut Session, masses: [f64; 2]) {
    let numbers: Vec<u32> = session.objects().iter().map(|o| o.number).collect();
    Own::change(session, "mass of an object", |own| {
        for (number, value) in numbers.into_iter().zip(masses) {
            own.masses.insert(number, Weighed { value, half: 0.0 });
        }
    })
    .unwrap();
}

fn answer(session: &Session) -> Option<Answer> {
    let meeting = Now::of(session).meeting?.ok()?;
    Some(meeting.outcome?.ok()?.answer)
}

#[test]
fn every_step_is_read_from_the_project() {
    let next = |project: Project| Now::of(&open(project)).next();
    let whole = project();
    assert_eq!(next(opened().project), Some(Stage::Length));

    let mut unscaled = whole.clone();
    unscaled.calibration.scale = None;
    assert_eq!(next(unscaled), Some(Stage::Length));
    let mut other = whole.clone();
    other.calibration.unit = "ft".into();
    let now = Now::of(&open(other));
    assert_eq!(now.next(), Some(Stage::Length));
    assert!(now.length_problem.is_some());

    let keep = |which: usize, frames: std::ops::Range<usize>| {
        let mut project = whole.clone();
        project.objects[which]
            .marks
            .retain(|frame, _| frames.contains(frame));
        next(project)
    };
    // Whichever of them is empty, one is there.
    assert_eq!(keep(0, 0..0), Some(Stage::Other));
    assert_eq!(keep(1, 0..0), Some(Stage::Other));
    assert_eq!(keep(0, 20..29), Some(Stage::One));
    assert_eq!(keep(1, 20..29), Some(Stage::Other));
    assert_eq!(keep(1, 20..40), Some(Stage::Masses));

    let mut session = open(whole.clone());
    weigh(&mut session, [0.2, 0.3]);
    assert_eq!(Now::of(&session).next(), None);
    assert_eq!(answer(&session), Some(Answer::Within));
    session.undo();
    assert_eq!(Now::of(&session).next(), Some(Stage::Masses));

    // They never meet in the part that is left.
    let mut short = whole;
    for object in &mut short.objects {
        object.marks.retain(|frame, _| *frame < 25);
    }
    let mut session = open(short);
    weigh(&mut session, [0.2, 0.3]);
    assert_eq!(Now::of(&session).next(), Some(Stage::Moment));
}

#[test]
fn a_mass_saved_with_the_object_counts_until_another_is_typed() {
    let mut project = project();
    project.objects[0].mass = Some(Measured::new(0.2, 0.001));
    project.objects[1].mass = Some(Measured::new(-0.3, 0.0));
    let mut session = open(project);
    let masses = |session: &Session| {
        let own = Now::of(session).own;
        let objects = session.objects().iter();
        let masses = objects.map(|object| Some(mass(session, &own, object)?.value));
        masses.collect::<Vec<_>>()
    };
    assert_eq!(masses(&session), [Some(0.2), None]);
    weigh(&mut session, [0.5, 0.3]);
    assert_eq!(masses(&session), [Some(0.5), Some(0.3)]);
}

#[test]
fn numbers_that_make_no_sense_are_refused() {
    let session = open(project());
    let last = session.clip.last();
    let with = |value: f64, half: f64| Own {
        masses: [(1, Weighed { value, half })].into(),
        ..Own::default()
    };
    assert!(Own::default().is_sound(last) && with(0.2, 0.001).is_sound(last));
    for (value, half) in [
        (0.0, 0.0),
        (-0.2, 0.0),
        (1e300, 0.0),
        (f64::NAN, 0.0),
        (0.2, 0.2),
        (0.2, -0.1),
        (0.2, f64::NAN),
    ] {
        assert!(!with(value, half).is_sound(last), "{value} ± {half}");
    }
    for (touch, apart) in [(Some(last + 1), 0), (None, last + 1), (Some(usize::MAX), 0)] {
        let own = Own {
            touch,
            apart,
            ..Own::default()
        };
        assert!(!own.is_sound(last), "{own:?}");
    }
    let many = (0..1000).map(|k| {
        (
            k,
            Weighed {
                value: 1.0,
                half: 0.0,
            },
        )
    });
    let own = Own {
        masses: many.collect(),
        ..Own::default()
    };
    assert!(!own.is_sound(last));
}

/// Older versions refuse what they do not know, so nothing is written that is not needed.
/// The next clip has other objects.
#[test]
fn it_is_only_saved_when_needed_and_not_taken_to_the_next_clip() {
    let mut session = open(project());
    let saved = |session: &Session| {
        let guide = &session.project().tools["guide"];
        guide.get("momentum").is_some()
    };
    assert!(!saved(&session));
    weigh(&mut session, [0.2, 0.3]);
    assert!(saved(&session));
    let next = Guide::of(&session).unwrap().without_this();
    assert!(next.momentum.is_empty());
    assert_eq!(next.chosen.as_deref(), Some(KEY));
}

#[test]
fn a_number_says_whether_its_uncertainty_is_known() {
    use super::words::{MOMENTUM, difference, told};
    let value = Measured::new(-0.0512, 0.001);
    let known = told(value, MOMENTUM, true);
    assert!(
        known.starts_with("−0.051") && known.contains(" ±\u{a0}0.00"),
        "{known}"
    );
    let unknown = told(value, MOMENTUM, false);
    assert!(unknown.starts_with("−0.0512\u{a0}kg\u{a0}m"), "{unknown}");
    assert!(unknown.ends_with(" (±\u{a0}not\u{a0}known)"), "{unknown}");

    let parts = [Measured::new(0.08, 0.001); 2];
    let value = |change| difference(Measured::new(change, 0.002), parts).value;
    assert_eq!([value(-7e-15), value(1e-5)], [0.0, 1e-5]);
}

/// The points end soon after the frame that somebody chose, or begin soon before it.
#[test]
fn a_chosen_moment_with_too_few_points_is_not_done_and_leads_to_the_missing_ones() {
    let mut project = project();
    for object in &mut project.objects {
        object.marks.retain(|frame, _| (10..50).contains(frame));
    }
    for (touch, is_missing) in [(46, 50..FRAMES), (12, 0..10)] {
        let mut session = open(project.clone());
        weigh(&mut session, [0.2, 0.3]);
        assert_eq!(Now::of(&session).next(), None);
        let numbers = Now::of(&session).numbers().unwrap();
        let moment = Moment {
            touch: Some(touch),
            apart: 0,
        };
        Own::change(&mut session, "moment", |own| {
            own.set_moment(numbers, moment)
        })
        .unwrap();
        // As often as the program says where to go, and somebody clicks in every frame shown.
        let mut clicks = 0;
        while Now::of(&session).next() == Some(Stage::Moment) {
            let now = Now::of(&session);
            let mut places = [0, 1].into_iter();
            let to = places.find_map(|place| Some((place, now.to_mark(&session, place)?)));
            let (place_of, frame) = to.expect("a frame to go to");
            assert!(is_missing.contains(&frame), "{frame} for {touch}");
            let mut project = session.project().clone();
            let mark = Mark::by_hand(frame as f64 / RATE, place(place_of, frame), 14.0);
            project.objects[place_of].marks.insert(frame, mark);
            session = Session::new(Opened {
                project,
                ..opened()
            });
            clicks += 1;
            assert!(clicks < 20, "it never gets there");
        }
        assert_eq!(Now::of(&session).next(), None);
        let now = Now::of(&session);
        assert_eq!([0, 1].map(|place| now.to_mark(&session, place)), [None; 2]);
    }
}

#[test]
fn a_moment_is_only_for_the_two_objects_it_was_said_of() {
    let mut own = Own::default();
    let moment = Moment {
        touch: Some(20),
        apart: 2,
    };
    own.set_moment([1, 2], moment);
    assert_eq!(own.moment([1, 2]), moment);
    assert_eq!(own.moment([1, 3]), Moment::default());
    own.set_moment([1, 2], Moment::default());
    assert!(own.is_empty());
}
