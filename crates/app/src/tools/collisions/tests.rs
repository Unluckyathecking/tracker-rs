//! Two objects with known masses that bounce off each other.

mod contact;
mod count;
mod measure;
mod places;

use super::model::{Choice, Edge, Sides, mass, set_mass, why_not};
use super::reading::{Reading, read};
use super::*;
use crate::model::Opened;
use crate::model::testing::{FRAMES, RATE, opened};
use tracker_core::analysis::{AboutLine, Distance};
use tracker_core::bodies::{Collision, Verdict};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Bounce, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const PIXELS_PER_METRE: f64 = 300.0;
const MASSES: [f64; 2] = [0.2, 0.3];
/// In m/s, worked out by hand for a coefficient of restitution of 0.8.
const BEFORE: [f64; 2] = [1.0, -0.4];
const AFTER: [f64; 2] = [-0.512, 0.608];
/// Between frames 29 and 30.
const CONTACT: f64 = 29.5 / RATE;

fn place(which: usize, time: f64, noise: &mut Noise) -> Point {
    let speeds = if time < CONTACT { BEFORE } else { AFTER };
    let start = [350.0, 410.0][which];
    let gone = PIXELS_PER_METRE * speeds[which] * (time - CONTACT);
    Point::new(start + gone, 260.0) + Point::new(noise.gaussian(), noise.gaussian()) * 0.05
}

/// Both followed in every frame, with a known length of this many units.
fn project(length: f64, unit: &str) -> Project {
    let mut project = opened().project;
    let mut noise = Noise::new(5);
    for (which, name) in ["Red", "Green"].into_iter().enumerate() {
        let mut object = TrackedObject::new(name);
        for frame in 0..FRAMES {
            let time = frame as f64 / RATE;
            let mark = Mark {
                cov: Cov2::round(if frame == 0 { 0.0 } else { 0.05 }),
                run: Some(which as u32),
                ..Mark::by_hand(time, place(which, time, &mut noise), 14.0)
            };
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
    }
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(100.0, 400.0),
        b: Point::new(400.0, 400.0),
        length,
    });
    project.calibration.unit = unit.into();
    project
}

fn open(project: Project) -> Session {
    Session::new(Opened {
        project,
        ..opened()
    })
}

/// As if it had been typed in the box.
fn weigh(session: &mut Session, place: usize, mass: Measured) {
    let object = session.objects()[place].clone();
    set_mass(session, &object, mass).unwrap();
    session.settle();
}

fn mass_of(session: &Session, place: usize) -> Option<Measured> {
    mass(session, &session.objects()[place])
}

fn weighed(project: Project) -> Session {
    let mut session = open(project);
    for (place, mass) in MASSES.into_iter().enumerate() {
        weigh(&mut session, place, Measured::new(mass, 0.0));
    }
    session
}

fn metre() -> Project {
    project(1.0, "m")
}

fn by_hand(mut project: Project) -> Project {
    let marks = project.objects.iter_mut().map(|object| &mut object.marks);
    for mark in marks.flat_map(|marks| marks.values_mut()) {
        mark.run = None;
        mark.cov = Cov2::round(0.05);
    }
    project
}

fn reading(session: &Session) -> Reading {
    assert_eq!(why_not(session), None);
    read(session).unwrap()
}

fn collision(session: &Session) -> Collision {
    reading(session).collision.unwrap().unwrap()
}

/// Within three of its standard uncertainties, which are small.
fn assert_is(found: Measured, real: f64, most: f64) {
    let Measured { value, sigma } = found;
    assert!((value - real).abs() < 3.0 * sigma, "{found:?} {real}");
    assert!(sigma > 0.0 && sigma < most, "{found:?} {real}");
}

#[test]
fn momentum_is_kept_and_energy_is_lost() {
    let found = collision(&weighed(metre()));
    assert_is(found.before.total.momentum.x, 0.08, 0.004);
    assert_is(found.after.total.momentum.x, 0.08, 0.004);
    assert_is(found.before.total.kinetic_energy, 0.124, 0.004);
    assert_is(found.after.total.kinetic_energy, 0.08166, 0.004);
    assert_is(found.kinetic_energy.percent.unwrap(), -34.1, 2.0);
    assert_is(found.restitution.unwrap().coefficient, 0.8, 0.02);
    assert_ne!(found.momentum, Verdict::Differ);
    assert_eq!(found.energy, Verdict::Differ);
    for (which, moving) in found.before.objects.iter().enumerate() {
        assert_is(moving.velocity.x, BEFORE[which], 0.02);
    }
}

/// The core works in metres, whatever the known length was typed in.
#[test]
fn the_unit_of_length_changes_nothing() {
    let metres = collision(&weighed(metre()));
    for (length, unit) in [(100.0, "cm"), (1000.0, "mm")] {
        let other = collision(&weighed(project(length, unit)));
        let same = |a: Measured, b: Measured| {
            let close = |a: f64, b: f64| (a - b).abs() < 1e-6 * a.abs().max(1e-3);
            assert!(close(a.value, b.value), "{a:?} {b:?} in {unit}");
            assert!(close(a.sigma, b.sigma), "{a:?} {b:?} in {unit}");
        };
        let (a, b) = (metres.before.total, other.before.total);
        same(a.momentum.x, b.momentum.x);
        same(a.kinetic_energy, b.kinetic_energy);
        same(metres.momentum_change.x, other.momentum_change.x);
        same(metres.kinetic_energy.change, other.kinetic_energy.change);
        assert_eq!(metres.momentum, other.momentum);
    }
}

#[test]
fn slow_motion_and_another_zero_are_allowed_for() {
    let mut slow = metre();
    slow.filmed_at = Some(4.0 * RATE);
    let found = collision(&weighed(slow));
    assert_is(found.before.total.momentum.x, 4.0 * 0.08, 0.02);
    assert_is(found.before.total.kinetic_energy, 16.0 * 0.124, 0.06);

    let mut later = metre();
    later.time_origin = Some(0.4);
    let (now, then) = (weighed(later), weighed(metre()));
    let (now, then) = (reading(&now), reading(&then));
    assert_eq!(now.sides, then.sides);
    let momentum = |reading: Reading| {
        let found = reading.collision.unwrap().unwrap();
        found.after.total.momentum.x.value
    };
    assert!((momentum(now) - momentum(then)).abs() < 1e-6);
}

#[test]
fn nothing_is_worked_out_until_both_masses_are_known() {
    let mut session = open(by_hand(metre()));
    assert!(reading(&session).collision.is_none());
    weigh(&mut session, 0, Measured::new(0.2, 0.0));
    assert!(reading(&session).collision.is_none());
    weigh(&mut session, 1, Measured::new(0.3, 0.001));
    let about = reading(&session).about;
    assert!(about.contains("mass of Red has no ±"), "{about}");
    assert!(!about.contains("mass of Green"), "{about}");
    assert!(about.contains("does not cover a scale nearer"), "{about}");
    session.undo();
    assert_eq!(mass_of(&session, 1), None);
    assert_eq!(mass_of(&session, 0), Some(Measured::new(0.2, 0.0)));
    assert!(reading(&session).collision.is_none());
}

/// One followed place is enough, as its neighbours may be off together.
#[test]
fn only_places_put_by_hand_have_an_uncertainty() {
    let mut project = by_hand(metre());
    let hand = reading(&weighed(project.clone()));
    assert!(!hand.is_followed && hand.about.contains("± allows for"));
    for mark in project.objects[1].marks.values_mut().skip(40) {
        mark.run = Some(3);
    }
    let mixed = reading(&weighed(project));
    assert!(mixed.is_followed && !mixed.about.contains("± allows for"));
    assert!(
        mixed.about.contains("nearer to the camera"),
        "{}",
        mixed.about
    );
}

#[test]
fn frames_found_leave_the_contact_out_and_can_be_changed() {
    let mut session = weighed(metre());
    let first = reading(&session);
    let sides = first.sides.unwrap();
    assert!(first.is_suggested);
    assert!(sides.before.to <= 29 && sides.after.from >= 30, "{sides:?}");
    assert!(sides.before.to >= 25 && sides.after.from <= 34, "{sides:?}");

    let sides = sides.further_apart(&first.shared);
    let objects = Some(first.objects.map(|object| object.number));
    let choice = Choice {
        objects,
        sides,
        ..Choice::of(&session).unwrap()
    };
    choice.save(&mut session, "frames").unwrap();
    let bytes = session.project().to_bytes().unwrap();
    let again = open(Project::from_bytes(&bytes).unwrap());
    let now = reading(&again);
    assert!(!now.is_suggested);
    assert_eq!(now.sides.ok(), sides);
    let used = now.collision.unwrap().unwrap().before.frames;
    let inside = sides.unwrap().before;
    assert_eq!(used, inside.to - inside.from + 1);
}

/// Frames from the wrong side of the knock, or from while it lasts, spoil a speed.
#[test]
fn frames_that_reach_into_the_knock_are_warned_of() {
    let mut session = weighed(metre());
    let clear = reading(&session);
    assert!(clear.warnings.is_empty(), "{:?}", clear.warnings);
    let sides = clear.sides.unwrap();
    let numbers = clear.objects.map(|object| object.number);
    for (edge, frame, side) in [
        (Edge::BeforeTo, 32, "before"),
        (Edge::AfterFrom, 27, "after"),
    ] {
        let apart = match edge {
            Edge::BeforeTo => sides.with(Edge::AfterFrom, 36),
            _ => sides.with(Edge::BeforeTo, 24),
        };
        let choice = Choice {
            objects: Some(numbers),
            sides: apart.unwrap().with(edge, frame),
            ..Choice::of(&session).unwrap()
        };
        choice.save(&mut session, "frames").unwrap();
        let found = reading(&session);
        let start = format!("The frames used {side} the contact reach into it");
        let is_told = found.warnings[0].starts_with(&start);
        assert!(is_told, "{:?}", found.warnings);
        // It matters: the speeds are far from the real ones.
        let found = found.collision.unwrap().unwrap();
        let (one, other) = match edge {
            Edge::BeforeTo => (found.before.objects[0].velocity.x, BEFORE[0]),
            _ => (found.after.objects[0].velocity.x, AFTER[0]),
        };
        assert!((one.value - other).abs() > 0.05, "{one:?} {other}");
    }
}

#[test]
fn too_few_frames_on_a_side_are_said_with_what_to_do() {
    let mut session = weighed(metre());
    let clear = reading(&session);
    let sides = clear.sides.unwrap();
    let choice = Choice {
        objects: Some(clear.objects.map(|object| object.number)),
        sides: sides.with(Edge::BeforeFrom, sides.before.to - 3),
        ..Choice::of(&session).unwrap()
    };
    choice.save(&mut session, "frames").unwrap();
    let why = reading(&session).collision.unwrap().unwrap_err();
    assert!(why.contains("There are 4. Mark more of them"), "{why}");
}

#[test]
fn without_a_collision_the_frame_can_be_said() {
    let mut project = metre();
    // The second one goes on beside the first.
    let marks = project.objects[0].marks.clone();
    project.objects[1].marks = marks;
    for mark in project.objects[1].marks.values_mut() {
        mark.pixel.y += 100.0;
    }
    let mut session = weighed(project);
    let found = reading(&session);
    let why = found.sides.unwrap_err();
    assert!(why.contains("Move along the video"), "{why}");
    assert!(found.collision.is_none());
    let choice = Choice {
        objects: Some(found.objects.map(|object| object.number)),
        sides: Sides::around(30, &found.shared),
        ..Choice::of(&session).unwrap()
    };
    assert!(choice.sides.is_some());
    choice.save(&mut session, "frames").unwrap();
    // Nothing can tell whether these are clear of it.
    let warnings = reading(&session).warnings;
    assert!(
        warnings[0].starts_with("The points do not show clearly"),
        "{warnings:?}"
    );
}

#[test]
fn places_that_may_be_wrong_are_pointed_out() {
    let mut project = metre();
    assert!(reading(&weighed(project.clone())).warnings.is_empty());
    project.objects[0].to_check.extend([10, 11]);
    for (_, mark) in project.objects[1].marks.range_mut(15..) {
        mark.run = Some(7);
    }
    let warnings = reading(&weighed(project)).warnings;
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].starts_with("Red: 2 places used here have not been checked"));
    assert!(warnings[1].starts_with("Green was clicked again in the frames used before"));
}

#[test]
fn an_object_that_is_gone_takes_its_frames_with_it() {
    let mut project = metre();
    let mut third = project.objects[1].clone();
    third.name = "Blue".into();
    project.objects.push(third);
    let mut session = weighed(project);
    let numbers = [session.objects()[0].number, session.objects()[2].number];
    let sides = Sides::around(29, &reading(&session).shared);
    let sides = sides.unwrap().with(Edge::BeforeFrom, 5);
    let choice = Choice {
        objects: Some(numbers),
        sides,
        ..Choice::of(&session).unwrap()
    };
    choice.save(&mut session, "frames").unwrap();
    let names = |session: &Session| reading(session).objects.map(|object| object.name);
    assert_eq!(names(&session), ["Red", "Blue"]);
    assert_eq!(reading(&session).sides.ok(), sides);
    session.remove_object(2);
    assert_eq!(names(&session), ["Red", "Green"]);
    assert!(reading(&session).is_suggested);
    session.undo();
    assert_eq!(names(&session), ["Red", "Blue"]);
    assert_eq!(reading(&session).sides.ok(), sides);
}

#[test]
fn it_says_what_is_missing() {
    let why = |project: Project| why_not(&open(project)).unwrap_or_default();
    let mut one = metre();
    one.objects.truncate(1);
    assert!(why(one).contains("two objects"));
    let mut unscaled = metre();
    unscaled.calibration.scale = None;
    assert!(why(unscaled).contains("needs a known length"));
    assert!(why(project(3.0, "ft")).contains("not in m, cm or mm"));
}

#[test]
fn a_choice_that_makes_no_sense_is_not_used_and_not_written_over() {
    let sides = Sides::around(20, &(0..FRAMES).collect::<Vec<_>>()).unwrap();
    let mut late = sides;
    late.after.to = FRAMES;
    let mut crossed = sides;
    crossed.before.to = sides.after.from;
    for (objects, sides) in [
        (Some([0, 0]), None),
        (None, Some(sides)),
        (Some([0, 1]), Some(late)),
        (Some([0, 1]), Some(crossed)),
    ] {
        let mut project = metre();
        let choice = Choice {
            objects,
            sides,
            ..Choice::default()
        };
        project.set_part(model::KEY, &choice).unwrap();
        let session = open(project);
        assert!(Choice::of(&session).is_err(), "{choice:?}");
        assert!(why_not(&session).is_some_and(|why| why.contains("makes no sense")));
    }
}

/// It was given on the command line, or comes along with the settings of an earlier run.
#[test]
fn a_mass_that_the_project_has_is_used_until_another_is_typed() {
    let mut project = metre();
    let given = Measured::new(0.25, 0.001);
    project.objects[0].mass = Some(given);
    let mut session = open(project);
    assert_eq!(
        (mass_of(&session, 0), mass_of(&session, 1)),
        (Some(given), None)
    );
    weigh(&mut session, 0, Measured::new(0.2, 0.0));
    assert_eq!(mass_of(&session, 0), Some(Measured::new(0.2, 0.0)));
    session.undo();
    assert_eq!(mass_of(&session, 0), Some(given));
}

#[test]
fn a_mass_stays_with_its_object_and_goes_with_it() {
    let mut project = metre();
    project.objects.push(project.objects[1].clone());
    let mut session = weighed(project);
    let third = Measured::new(0.7, 0.0);
    weigh(&mut session, 2, third);
    session.remove_object(0);
    assert_eq!(mass_of(&session, 1), Some(third));
    let bytes = session.project().to_bytes().unwrap();
    let mut again = open(Project::from_bytes(&bytes).unwrap());
    assert_eq!(mass_of(&again, 1), Some(third));
    weigh(&mut again, 1, Measured::new(0.8, 0.0));
    assert_eq!(Choice::of(&again).unwrap().masses.len(), 2);
}

#[test]
fn a_mass_that_makes_no_sense_is_not_used() {
    for mass in [
        Measured::new(0.0, 0.0),
        Measured::new(-1.0, 0.0),
        Measured::new(1e30, 0.0),
        Measured::new(0.2, 0.3),
        Measured::new(0.2, -0.1),
    ] {
        let mut project = metre();
        let choice = Choice {
            masses: [(0, mass)].into(),
            ..Choice::default()
        };
        // The project itself keeps no number that is impossible anywhere.
        let is_kept = project.set_part(model::KEY, &choice).is_ok();
        assert!(!is_kept || Choice::of(&open(project)).is_err(), "{mass:?}");
    }
}

/// What is wrong with a length or with following is wrong here too.
#[test]
fn doubts_about_the_points_and_the_length_are_told_first() {
    let mut project = metre();
    let about = AboutLine {
        distance: Distance::Other {
            line: 2.0,
            motion: 1.0,
        },
        ..AboutLine::default()
    };
    project.set_part(AboutLine::KEY, &about).unwrap();
    let still = project.objects[1].marks[&0].pixel;
    for mark in project.objects[1].marks.values_mut() {
        mark.pixel = still;
    }
    let mut session = weighed(project);
    let choice = Choice {
        objects: Some([0, 1].map(|place| session.objects()[place].number)),
        sides: Sides::around(30, &(0..FRAMES).collect::<Vec<_>>()),
        ..Choice::of(&session).unwrap()
    };
    choice.save(&mut session, "frames").unwrap();
    let doubt = session.project().distance_doubt().unwrap();
    let warnings = reading(&session).warnings;
    assert_eq!(warnings[0], doubt);
    let start = "Green: This object hardly moved";
    assert!(warnings[1].starts_with(start), "{warnings:?}");
}
