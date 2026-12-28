//! Angles of a wheel that is known, without a window.

use super::model::{KEY, mark};
use super::work::Why;
use super::*;
use crate::model::testing::{opened, session as empty};
use std::f64::consts::{PI, TAU};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Bounce, Mark, TrackedObject};

const PIVOT: Point = Point::new(320.0, 240.0);
const RADIUS: f64 = 100.0;
const PLACE: About = About::Place { at: PIVOT };

/// Where something at this angle is in the picture, whose y goes down.
fn at(centre: Point, angle: f64) -> Point {
    centre + Point::new(RADIUS * angle.cos(), -RADIUS * angle.sin())
}

/// Followed from the first frame on, or clicked frame by frame.
fn object(name: &str, run: Option<u32>, place: impl Fn(f64) -> Option<Point>) -> TrackedObject {
    let clip = opened().clip;
    let mut object = TrackedObject::new(name);
    for (frame, time) in clip.times.iter().enumerate() {
        let Some(place) = place(*time) else {
            continue;
        };
        let mut mark = Mark::by_hand(*time, place, 12.0);
        if run.is_some() {
            mark = Mark {
                cov: Cov2::round(0.02),
                run,
                ..mark
            };
        }
        object.marks.insert(frame, mark);
    }
    object
}

fn with(objects: Vec<TrackedObject>) -> Session {
    let mut opened = opened();
    opened.project.objects = objects;
    Session::new(opened)
}

/// A wheel with this angle at each time, about a point on the video.
fn wheel(angle: impl Fn(f64) -> f64) -> Session {
    let mut session = with(vec![object("Mark", Some(1), |t| Some(at(PIVOT, angle(t))))]);
    Settings::set_about(&mut session, Some(PLACE)).unwrap();
    session
}

fn work(session: &Session) -> Work {
    let about = Settings::of(session).unwrap().about.unwrap();
    Work::of(session, about).unwrap()
}

#[test]
fn a_wheel_keeps_counting_past_a_full_turn() {
    for way in [1.0, -1.0] {
        let truth = |t: f64| way * (0.5 + 2.5 * TAU * t + 3.0 * t * t);
        let session = wheel(truth);
        let work = work(&session);
        assert_eq!(work.rows.len(), 60);
        for (row, at) in session.analysis().rows.iter().zip(&work.rows) {
            let (t, at) = (row.state.time, at.unwrap());
            assert!((at.angle.value - truth(t)).abs() < 1e-9, "{t}");
            let velocity = way * (2.5 * TAU + 6.0 * t);
            assert!((at.velocity.unwrap().value - velocity).abs() < 0.01);
            assert!((at.acceleration.unwrap().value - way * 6.0).abs() < 0.3);
        }
        assert!(work.notes.is_empty(), "{:?}", work.notes);
        // It got faster, so there is an average, and it says so.
        let round = work.round.unwrap();
        assert_eq!((round.turns, round.is_steady), (2, Some(false)));
        let speed = 2.5 * TAU;
        let two = ((speed * speed + 4.0 * 3.0 * 2.0 * TAU).sqrt() - speed) / 6.0;
        assert!((round.period.value - two / 2.0).abs() < 1e-4);
        assert!(words::about_round(&round).contains("averages"));
    }
}

#[test]
fn a_steady_wheel_has_a_period_and_a_frequency() {
    let round = work(&wheel(|t| 3.0 * TAU * t)).round.unwrap();
    assert_eq!((round.turns, round.is_steady), (2, Some(true)));
    assert!((round.frequency.value - 3.0).abs() < 1e-9);
    assert!((round.period.value - 1.0 / 3.0).abs() < 1e-9);
    // Both are out by the same part.
    let part = round.period.sigma / round.period.value;
    assert!((round.frequency.sigma / 3.0 - part).abs() < 1e-12 && part > 1e-4);
    let [period, frequency] = words::round(&round);
    assert!(period.contains("± ") && period.ends_with(" s"), "{period}");
    assert!(frequency.ends_with(" Hz"), "{frequency}");
}

/// Angles of a ball on a string in an upright circle, fastest at the bottom, and its period.
fn upright(start: f64, speed: f64) -> (impl Fn(f64) -> f64, f64) {
    const STEP: f64 = 1e-5;
    let rate = move |angle: f64| speed * (1.0 + 0.6 * angle.cos()).sqrt();
    let mut angles = vec![start];
    while angles.len() < 100_001 {
        let angle = angles[angles.len() - 1];
        angles.push(angle + STEP * rate(angle + STEP / 2.0 * rate(angle)));
    }
    let count = 10_000;
    let part = TAU / f64::from(count);
    let period = (0..count).map(|k| part / rate(f64::from(k) * part)).sum();
    (move |t: f64| angles[(t / STEP).round() as usize], period)
}

/// Half a turn more would make the period wrong, as each half takes its own time.
#[test]
fn an_uneven_circle_has_the_period_of_whole_turns() {
    for start in [0.0, 1.0, 2.0, 3.0, 4.5] {
        let (angle, period) = upright(start, 1.5 * TAU);
        let round = work(&wheel(angle)).round.unwrap();
        assert_eq!((round.turns, round.is_steady), (1, None));
        assert!(
            (round.period.value - period).abs() < 3e-4,
            "{round:?} {period}"
        );
        assert!(words::about_round(&round).contains("One turn does not show"));
        // Every turn is like the one before, however uneven it is in itself.
        let (angle, period) = upright(start, 3.0 * TAU);
        let round = work(&wheel(angle)).round.unwrap();
        assert_eq!((round.turns, round.is_steady), (2, Some(true)));
        assert!(
            (round.period.value - period).abs() < 3e-4,
            "{round:?} {period}"
        );
    }
}

/// Errors as they are made: of each place, of the click that it was followed from, and of the
/// click on the point.
#[test]
fn the_period_is_within_its_uncertainty() {
    let mut seed = 1_u64;
    let mut uniform = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1_u64 << 53) as f64
    };
    let mut normal = move || (0..12).map(|_| uniform()).sum::<f64>() - 6.0;
    const TRIALS: usize = 200;
    for run in [Some(1), None] {
        let (mut held, mut steady) = (0, 0);
        for trial in 0..TRIALS {
            let start = TAU * trial as f64 / TRIALS as f64;
            let (angle, period) = upright(start, 3.0 * TAU);
            let mut off = |size: f64| Point::new(size * normal(), size * normal());
            let click = 0.8;
            let (own, noise) = if run.is_some() {
                (click, 0.1)
            } else {
                (0.0, click)
            };
            let own = off(own);
            let mut mark = object("Ball", run, |t| Some(at(PIVOT, angle(t)) + own));
            for mark in mark.marks.values_mut() {
                mark.pixel = mark.pixel + off(noise);
                mark.cov = Cov2::round(noise);
            }
            let mut session = with(vec![mark]);
            let about = About::Place {
                at: PIVOT + off(click),
            };
            Settings::set_about(&mut session, Some(about)).unwrap();
            let round = work(&session).round.unwrap();
            let miss = (round.period.value - period).abs();
            held += usize::from(miss <= 1.96 * round.period.sigma);
            steady += usize::from(round.is_steady == Some(true));
        }
        assert!(held >= TRIALS * 92 / 100, "{run:?}: {held}");
        assert!(steady >= TRIALS * 95 / 100, "{run:?}: {steady}");
    }
}

#[test]
fn there_is_no_period_without_a_whole_turn_or_with_a_swing() {
    assert_eq!(work(&wheel(|t| 0.9 * TAU * t)).round, None);
    // It goes round once and then most of the way back.
    let there_and_back = |t: f64| 1.6 * TAU * (PI * t * 1.2).sin();
    assert_eq!(work(&wheel(there_and_back)).round, None);
}

/// A click that is out by a pixel or two is allowed for in every number.
#[test]
fn the_error_of_the_click_on_the_point_is_in_the_uncertainty() {
    let truth = |t: f64| 0.3 + 1.5 * TAU * t;
    let mut session = wheel(truth);
    let exact = work(&session);
    let click = session.project().calibration.click_error();
    let least = click / RADIUS;
    for found in &exact.rows {
        // The click on the point, and the one that the mark was followed from.
        let sigma = found.unwrap().angle.sigma;
        assert!((least * 1.3..least * 1.6).contains(&sigma), "{sigma}");
    }
    let off = About::Place {
        at: PIVOT + Point::new(1.5 * click, -click),
    };
    Settings::set_about(&mut session, Some(off)).unwrap();
    let off = work(&session);
    for ((row, found), exact) in session
        .analysis()
        .rows
        .iter()
        .zip(&off.rows)
        .zip(&exact.rows)
    {
        let (found, exact) = (found.unwrap(), exact.unwrap());
        let held = |found: tracker_core::geom::Measured, truth: f64| {
            (found.value - truth).abs() <= 1.96 * found.sigma
        };
        assert!(held(found.angle, truth(row.state.time)));
        assert!(held(found.velocity.unwrap(), exact.velocity.unwrap().value));
    }
}

#[test]
fn close_to_the_point_the_angle_is_not_known() {
    // Straight through the point.
    let mut session = with(vec![object("Ball", Some(1), |t| {
        Some(PIVOT + Point::new(20.0 * (t - 0.5), 0.0))
    })]);
    Settings::set_about(&mut session, Some(PLACE)).unwrap();
    let found = work(&session);
    assert_eq!(found.rows[30], Err(Why::TooClose));
    assert!(found.rows[0].is_ok() && found.rows[59].is_ok());
    let count = found.rows.iter().filter(|at| at.is_err()).count();
    let said = format!("{count} frames have no angle");
    assert!(found.notes[0].starts_with(&said), "{:?}", found.notes);
    // The core has nothing left to say about it.
    let close = found.notes.iter().filter(|note| note.contains("too close"));
    assert_eq!(close.count(), 1);
    assert_eq!(found.round, None);
    // The table has empty cells there and no number.
    let columns = Turns::default().columns(&session);
    assert!(columns.iter().all(|column| column.value(30).is_none()));
    assert!(columns[0].value(0).is_some());

    // An object that never leaves the point has no angle at all.
    let mut session = with(vec![object("Ball", Some(1), |_| Some(PIVOT))]);
    Settings::set_about(&mut session, Some(PLACE)).unwrap();
    assert!(
        work(&session)
            .rows
            .iter()
            .all(|at| *at == Err(Why::TooClose))
    );
}

#[test]
fn another_object_can_be_the_point() {
    let hub = |t: f64| Point::new(200.0 + 100.0 * t, 250.0 + 30.0 * t);
    let truth = |t: f64| 1.0 - 2.0 * TAU * t;
    // The hub is not found all the time.
    let seen = |t: f64| (!(0.4..0.45).contains(&t)).then(|| hub(t));
    let mut session = with(vec![
        object("Mark", Some(1), |t| Some(at(hub(t), truth(t)))),
        object("Hub", Some(2), seen),
    ]);
    let numbers: Vec<u32> = session.objects().iter().map(|o| o.number).collect();
    let about = |number| Some(About::Object { number });
    Settings::set_about(&mut session, about(numbers[1])).unwrap();
    let found = work(&session);
    assert_eq!(found.rows[25], Err(Why::NoCentre));
    for (row, at) in session.analysis().rows.iter().zip(&found.rows) {
        if let Ok(at) = at {
            assert!((at.angle.value - truth(row.state.time)).abs() < 1e-9);
        }
    }
    assert!((found.round.unwrap().frequency.value - 2.0).abs() < 1e-6);
    assert_eq!(
        model::centre_in(&session, about(numbers[1]).unwrap(), 25),
        None
    );

    // Neither itself nor one that is gone.
    for number in [numbers[0], 99] {
        Settings::set_about(&mut session, about(number)).unwrap();
        let why = Work::of(&session, about(number).unwrap()).unwrap_err();
        assert!(why.ends_with("Choose another point."), "{why}");
        assert!(Turns::default().columns(&session).is_empty());
    }
}

/// The places after a new click are a little to one side, which is no turning.
#[test]
fn a_new_click_on_the_way_gives_no_speed_of_its_own() {
    let truth = |t: f64| 0.2 + TAU * t;
    let mut mark = object("Mark", Some(1), |t| Some(at(PIVOT, truth(t))));
    for (_, mark) in mark.marks.range_mut(30..) {
        mark.run = Some(2);
        mark.pixel = mark.pixel + Point::new(1.0, 1.0);
    }
    let mut session = with(vec![mark]);
    Settings::set_about(&mut session, Some(PLACE)).unwrap();
    for at in work(&session).rows {
        let velocity = at.unwrap().velocity.unwrap();
        assert!((velocity.value - TAU).abs() < 1.96 * velocity.sigma);
        assert!((velocity.value - TAU).abs() < 0.1, "{velocity:?}");
    }
}

#[test]
fn places_put_by_hand_work_too() {
    let mut session = with(vec![object("Mark", None, |t| {
        Some(at(PIVOT, 2.0 * TAU * t))
    })]);
    Settings::set_about(&mut session, Some(PLACE)).unwrap();
    let found = work(&session);
    assert!(!found.is_followed);
    assert!((found.round.unwrap().frequency.value - 2.0).abs() < 1e-6);
}

#[test]
fn degrees_or_radians_as_the_student_chooses() {
    let mut session = wheel(|t| TAU * t);
    let tool = Turns::default();
    let units = |session: &Session| -> Vec<String> {
        let columns = tool.columns(session);
        columns.into_iter().map(|column| column.unit).collect()
    };
    let half = |session: &Session| tool.columns(session)[0].value(30).unwrap().value();
    assert_eq!(units(&session), ["°", "° s⁻¹", "° s⁻²"]);
    assert!((half(&session) - 180.0).abs() < 1e-6);
    Settings::set_unit(&mut session, Unit::Radians).unwrap();
    assert_eq!(units(&session), ["rad", "rad s⁻¹", "rad s⁻²"]);
    assert!((half(&session) - PI).abs() < 1e-8);
    // A formula made for one unit finds nothing in the other, and says so.
    let names = |session: &Session| tool.columns(session).into_iter().map(|c| c.name);
    let radians: Vec<String> = names(&session).collect();
    session.undo();
    assert!(names(&session).all(|name| !radians.contains(&name)));
    assert!((half(&session) - 180.0).abs() < 1e-6);
    session.undo();
    assert!(tool.columns(&session).is_empty());
    session.redo();
    assert_eq!(tool.columns(&session).len(), 3);
}

/// The window is not there to say it when a table is read.
#[test]
fn the_table_says_what_the_angles_are_about() {
    let mut session = wheel(|t| 2.0 * TAU * t);
    let note = |session: &Session| {
        let columns = Turns::default().columns(session);
        format!("{:?}", columns[0])
    };
    let said = note(&session);
    for part in [
        "Turning: angles are about a point clicked at x = 320, y = 240 pixels.",
        "anticlockwise",
        "Frequency: ",
        "lens",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    Settings::set_about(&mut session, Some(About::Origin)).unwrap();
    assert!(note(&session).contains(words::START));
}

#[test]
fn numbers_that_make_no_sense_are_refused_and_kept() {
    let off = |x: f64, y: f64| Settings {
        about: Some(About::Place {
            at: Point::new(x, y),
        }),
        ..Settings::default()
    };
    for settings in [off(-1.0, 5.0), off(5.0, 481.0), off(1e9, 5.0)] {
        let mut session = wheel(|t| t);
        session.set_part(KEY, "", &settings).unwrap();
        let before = session.project().clone();
        let mut tool = Turns::default();
        assert!(tool.why_not(&session).unwrap().ends_with('.'));
        assert!(tool.columns(&session).is_empty());
        let touch = Touch::Click {
            frame: 0,
            at: PIVOT,
        };
        tool.touch(&mut session, touch);
        assert!(tool.problem.is_some());
        assert_eq!(session.project(), &before);
    }
}

#[test]
fn settings_from_a_later_version_are_left_as_they_are() {
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Later {
        about: Option<LaterAbout>,
        unit: Unit,
    }
    #[derive(PartialEq, serde::Serialize, serde::Deserialize)]
    enum LaterAbout {
        Place { at: Point, name: String },
    }
    let mut session = empty();
    let name = "axle".to_owned();
    let about = Some(LaterAbout::Place { at: PIVOT, name });
    let later = Later {
        about,
        unit: Unit::Degrees,
    };
    session.set_part(KEY, "", &later).unwrap();
    let before = session.project().clone();
    assert!(Turns::default().why_not(&session).is_some());
    assert!(Settings::set_unit(&mut session, Unit::Radians).is_err());
    assert_eq!(session.project(), &before);
}

#[test]
fn a_place_a_hair_outside_the_picture_is_put_on_its_edge() {
    let mut session = empty();
    let outside = About::Place {
        at: Point::new(640.2, -0.1),
    };
    Settings::set_about(&mut session, Some(outside)).unwrap();
    let edge = Point::new(640.0, 0.0);
    let about = Settings::of(&session).unwrap().about;
    assert_eq!(about, Some(About::Place { at: edge }));
    assert_eq!(mark(&session, 0, 0), None);
}

/// A wheel that is knocked turns the other way at once.
#[test]
fn no_speed_goes_across_a_marked_bounce() {
    let hit = 30.5 / 60.0;
    let truth = |t: f64| {
        0.5 + if t < hit {
            6.0 * t
        } else {
            6.0 * hit - 3.0 * (t - hit)
        }
    };
    let mut session = wheel(truth);
    let far = |session: &Session| {
        let work = work(session);
        let rows = session.analysis().rows.iter().zip(&work.rows);
        let off = rows.filter_map(|(row, at)| {
            let want = if row.state.time < hit { 6.0 } else { -3.0 };
            Some((at.ok()?.velocity?.value - want).abs())
        });
        off.fold(0.0, f64::max)
    };
    assert!(far(&session) > 1.0);
    session.mark_bounce(Bounce::after(30), None).unwrap();
    assert!(far(&session) < 0.01);
    let count = |session: &Session| {
        let work = work(session);
        let known = work.rows.iter().filter(|at| at.unwrap().velocity.is_some());
        known.count()
    };
    assert_eq!(count(&session), 60);
    // The angle is known inside a mark, and no speed is.
    session.undo();
    session
        .mark_bounce(Bounce::during(30).unwrap(), None)
        .unwrap();
    assert_eq!(count(&session), 59);
}
