//! Numbers, places and words without a window.

use super::mass::{HALF, Mass};
use super::model::{Look, metres};
use super::*;
use crate::model::Unit;
use crate::model::testing::{RATE, followed, opened, place, session};
use tracker_core::bodies::{self, Body, vectors};
use tracker_core::geom::{Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::project::{Mark, TrackedObject};

/// The number of the object that every clip begins with.
const FIRST: u32 = 0;

/// The object thrown upwards, at 100 pixels to the metre.
fn thrown() -> Session {
    let mut session = followed(0..0);
    set_length(&mut session, "2");
    session
}

fn set_length(session: &mut Session, text: &str) {
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = text.into();
    session.set_length();
}

/// Marked by hand at these places.
fn marked(places: impl IntoIterator<Item = Point>) -> Session {
    let mut opened = opened();
    let mut object = TrackedObject::new("Ball");
    for (frame, place) in places.into_iter().enumerate() {
        let mark = Mark::by_hand(opened.clip.time(frame), place, 12.0);
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    Session::new(opened)
}

fn turn_all_on(session: &mut Session) {
    for kind in Kind::ALL {
        Settings::turn(session, kind, true).unwrap();
        Settings::set_length(session, kind, 0.1).unwrap();
    }
}

fn arrow(session: &Session, frame: usize, kind: Kind) -> work::Arrow {
    let work = Work::of(session);
    let here = work.at(frame).expect("there is a point");
    let found = here.arrows.iter().find(|a| a.kind == kind);
    found.expect("it is worked out").clone()
}

fn tip(arrow: &work::Arrow) -> Point {
    match &arrow.drawn {
        Drawn::Arrow(way) => *way.last().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn mass(session: &Session) -> Option<(f64, f64)> {
    let mass = Settings::of(session).unwrap().mass(session, FIRST)?;
    Some((mass.kilograms, mass.half))
}

#[test]
fn arrows_are_as_long_as_the_truth_and_point_its_way() {
    let mut s = thrown();
    Settings::set_mass(&mut s, FIRST, "200 g").unwrap();
    turn_all_on(&mut s);
    let t = 12.0 / RATE;
    // Up in the world is down in the numbers of the picture.
    let v = Point::new(1.5, 5.0 - 9.81 * t);
    let a = Point::new(0.0, -9.81);
    for (kind, real) in [
        (Kind::Velocity, v),
        (Kind::Acceleration, a),
        (Kind::Momentum, v * 0.2),
        (Kind::Force, a * 0.2),
    ] {
        let arrow = arrow(&s, 12, kind);
        let found = arrow.found;
        assert!(
            (found.size.value / real.length() - 1.0).abs() < 1e-3,
            "{found:?}"
        );
        let angle = real.y.atan2(real.x).to_degrees().rem_euclid(360.0);
        let told = found.direction.unwrap();
        assert!((told.value - angle).abs() < 0.1, "{told:?} {angle}");
        // 0.1 m for 1 is 10 pixels.
        let end = place(12) + Point::new(real.x, -real.y) * 10.0;
        assert!(
            tip(&arrow).distance(end) < 0.05,
            "{kind:?}: {arrow:?} {end:?}"
        );
    }
}

/// A person sees the same motion, whatever axes they lay over it.
#[test]
fn tilted_axes_turn_the_numbers_and_not_the_arrows() {
    let mut s = thrown();
    turn_all_on(&mut s);
    let before = arrow(&s, 12, Kind::Velocity);
    let turn = 0.35;
    s.turn_axes(turn);
    s.settle();
    let after = arrow(&s, 12, Kind::Velocity);
    assert!(tip(&before).distance(tip(&after)) < 1e-6);
    let [before, after] = [before, after].map(|a| a.found.direction.unwrap());
    let off = before.value - after.value - turn.to_degrees();
    assert!(off.abs() < 1e-6, "{before:?} {after:?}");
    assert!((before.sigma - after.sigma).abs() < 0.2 * before.sigma);
}

/// A table filmed from its side: a place on it in metres, and where the picture shows it.
fn see(at: Point) -> Point {
    let depth = 4.0 + 0.8 * at.x + 1.5 * at.y;
    Point::new(320.0 + 600.0 * at.x / depth, 400.0 - 900.0 * at.y / depth)
}

/// Rolling along the table, seen at an angle.
fn on_a_table(start: Point, speed: Point) -> Session {
    let at = |n: usize| see(start + speed * (n as f64 / RATE));
    let mut s = marked((0..20).map(at));
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let corners = corners.map(|(x, y)| see(Point::new(x, y)));
    s.set_rectangle(corners, (1.0, 1.0), Unit::Metres).unwrap();
    s
}

#[test]
fn in_a_corrected_view_the_tip_is_where_the_picture_shows_it() {
    let (start, speed) = (Point::new(-0.5, 0.2), Point::new(2.0, 1.0));
    let mut s = on_a_table(start, speed);
    let mut offs = 0.0f64;
    for length in [0.1, 0.5, 1.0] {
        Settings::set_length(&mut s, Kind::Velocity, length).unwrap();
        let arrow = arrow(&s, 10, Kind::Velocity);
        let from = start + speed * (10.0 / RATE);
        let real = see(from + speed * length);
        assert!(tip(&arrow).distance(real) < 0.5, "{arrow:?} {real:?}");
        // What a plain scaling at the object would make of it.
        let near = (see(from + speed * 1e-6) - see(from)) * (length / 1e-6);
        offs = offs.max((see(from) + near).distance(real));
        assert_eq!(arrow.edge.len(), 49);
        let angle = arrow.found.direction.unwrap();
        assert!((angle.value - 26.565).abs() < HALF * angle.sigma + 0.1);
    }
    assert!(offs > 50.0, "{offs}: this view would not tell");
}

#[test]
fn an_arrow_past_the_horizon_is_refused_and_says_so() {
    // Towards the camera, which is 4 m away along the table.
    let mut s = on_a_table(Point::new(0.2, 0.5), Point::new(0.0, -1.0));
    Settings::set_length(&mut s, Kind::Velocity, 0.5).unwrap();
    assert!(matches!(
        arrow(&s, 10, Kind::Velocity).drawn,
        Drawn::Arrow(_)
    ));
    // The place that is meant is behind the camera, but the mapping has a number for it.
    Settings::set_length(&mut s, Kind::Velocity, 5.0).unwrap();
    let mapping = s.project().mapping().unwrap();
    assert!(mapping.to_pixel(Point::new(0.2, -4.6)).is_finite());
    let arrow = arrow(&s, 10, Kind::Velocity);
    assert_eq!(arrow.drawn, Drawn::TooLong);
    assert!(
        words::remark(&arrow, (640, 480))
            .unwrap()
            .contains("shorter")
    );
}

#[test]
fn a_corrected_lens_bends_the_arrow() {
    let mut s = thrown();
    let edge = [
        (60.0, 60.0),
        (190.0, 48.0),
        (320.0, 44.0),
        (450.0, 48.0),
        (580.0, 60.0),
    ];
    let edge = edge.map(|(x, y)| Point::new(x, y));
    s.set_edge(&edge).unwrap();
    Settings::set_length(&mut s, Kind::Velocity, 0.8).unwrap();
    let arrow = arrow(&s, 2, Kind::Velocity);
    let Drawn::Arrow(way) = &arrow.drawn else {
        panic!("{arrow:?}");
    };
    let mapping = s.project().mapping().unwrap();
    let start = mapping.to_world(way[0]);
    for (n, point) in way.iter().enumerate() {
        let part = n as f64 / (way.len() - 1) as f64;
        let real = start + arrow.found.parts * (0.8 * part);
        assert!(mapping.to_world(*point).distance(real) < 1e-4);
    }
    let (from, to) = (way[0], way[way.len() - 1]);
    let bent = way[way.len() / 2].distance((from + to) * 0.5);
    assert!(bent > 1.0, "{bent}: this lens would not tell");

    // So far out that the lens folds the picture, no place is right.
    Settings::set_length(&mut s, Kind::Velocity, 50.0).unwrap();
    assert_ne!(
        self::arrow(&s, 2, Kind::Velocity).drawn,
        Drawn::Arrow(Vec::new())
    );
    if let Drawn::Arrow(way) = self::arrow(&s, 2, Kind::Velocity).drawn {
        let end = start + arrow.found.parts * 50.0;
        let tip = way[way.len() - 1];
        assert!(mapping.to_world(tip).distance(end) < 0.5, "{tip:?}");
    }
}

/// An object at rest has no direction, however much its marks jump about.
#[test]
fn what_is_lost_in_the_noise_gets_no_direction() {
    let mut noise = tracker_core::synth::Noise::new(3);
    let mut jump = || Point::new(noise.gaussian(), noise.gaussian());
    let mut s = marked((0..40).map(|_| Point::new(320.0, 240.0) + jump()));
    set_length(&mut s, "2");
    Settings::turn(&mut s, Kind::Acceleration, true).unwrap();
    let work = Work::of(&s);
    for kind in [Kind::Velocity, Kind::Acceleration] {
        let arrows = work.all.iter().flat_map(|here| &here.arrows);
        let arrows: Vec<_> = arrows.filter(|a| a.kind == kind).collect();
        assert_eq!(arrows.len(), 40);
        let known = arrows.iter().filter(|a| a.found.direction.is_some());
        // One in twenty may look like a movement.
        let known = known.count();
        assert!(known <= 4, "{kind:?}: {known}");
        let lost = arrows.iter().find(|a| a.found.direction.is_none()).unwrap();
        assert_eq!(lost.drawn, Drawn::Unknown);
        assert!(!lost.edge.is_empty());
        let told = words::reading(lost, "m");
        assert!(told.contains('±') && !told.contains("direction"), "{told}");
        assert!(
            words::remark(lost, (640, 480))
                .unwrap()
                .contains("too large to tell")
        );
    }
}

/// The core works out the same vectors in another way, for points that were clicked.
#[test]
fn the_core_finds_the_same_vectors() {
    let mut s = marked((0..30).map(place));
    set_length(&mut s, "2");
    Settings::set_mass(&mut s, FIRST, "200 g").unwrap();
    Settings::set_half(&mut s, FIRST, "20 g").unwrap();
    turn_all_on(&mut s);
    let mapping = s.project().mapping().unwrap();
    let sample = |mark: &Mark| Sample {
        time: mark.time,
        position: mapping.to_world(mark.pixel),
        cov: mapping.covariance(mark.pixel, mark.cov),
    };
    let track = s.object().marks.values().map(sample).collect();
    let body = Body::new("Ball", Measured::new(0.2, 0.02 / HALF), track);
    let scale = s.analysis().scale_error;
    let window = s.project().window;
    for (kind, quantity) in [
        (Kind::Velocity, bodies::Quantity::Velocity),
        (Kind::Acceleration, bodies::Quantity::Acceleration),
        (Kind::Force, bodies::Quantity::NetForce),
    ] {
        let x_axis = Measured::new(0.0, 0.0);
        let bodies = std::slice::from_ref(&body);
        let theirs = vectors(bodies, quantity, x_axis, window, scale).unwrap();
        assert_eq!(theirs.len(), 30);
        for (frame, theirs) in theirs.iter().enumerate() {
            let (ours, theirs) = (arrow(&s, frame, kind).found, theirs.objects[0]);
            let parts = Point::new(theirs.vector.x.value, theirs.vector.y.value);
            assert!(ours.parts.distance(parts) < 1e-9 * parts.length());
            let share = ours.size.sigma / theirs.size.sigma;
            // The graph also allows for clicks that go wrong together, and the core's does not.
            assert!((0.999..1.6).contains(&share), "{kind:?} {frame}: {share}");
        }
    }
}

#[test]
fn the_error_of_the_mass_and_of_the_length_do_not_turn_an_arrow() {
    let mut s = thrown();
    Settings::set_mass(&mut s, FIRST, "200 g").unwrap();
    turn_all_on(&mut s);
    let sure = arrow(&s, 12, Kind::Force).found;
    Settings::set_half(&mut s, FIRST, "100 g").unwrap();
    let unsure = arrow(&s, 12, Kind::Force).found;
    assert!(unsure.size.sigma > 5.0 * sure.size.sigma);
    let half = HALF * unsure.size.sigma / unsure.size.value;
    assert!((half - 0.5).abs() < 0.03, "{half}");
    assert_eq!(unsure.direction, sure.direction);
    assert_eq!(unsure.size.value, sure.size.value);
}

/// The arrow of 1 N is as long on the picture in any unit of length.
#[test]
fn the_unit_of_length_changes_no_arrow() {
    let mut tips = Vec::new();
    for text in ["2 m", "200 cm", "2000 mm"] {
        let mut s = followed(0..0);
        set_length(&mut s, text);
        Settings::set_mass(&mut s, FIRST, "200 g").unwrap();
        turn_all_on(&mut s);
        let force = arrow(&s, 12, Kind::Force);
        let newtons = force.found.size.value;
        assert!((newtons - 1.962).abs() < 0.01, "{text}: {newtons}");
        tips.push(Kind::ALL.map(|kind| tip(&arrow(&s, 12, kind))));
    }
    for other in &tips[1..] {
        for (one, other) in tips[0].iter().zip(other) {
            assert!(one.distance(*other) < 1e-6);
        }
    }
}

/// With no choice made, most arrows are neither lost nor off the picture.
#[test]
fn the_usual_length_suits_the_clip() {
    for has_length in [true, false] {
        let mut s = followed(0..0);
        if has_length {
            set_length(&mut s, "2");
        }
        Settings::turn(&mut s, Kind::Acceleration, true).unwrap();
        let work = Work::of(&s);
        for kind in [Kind::Velocity, Kind::Acceleration] {
            let length = work.length(kind).unwrap();
            assert_eq!(steps::round(length), length);
            let arrows = work.all.iter().flat_map(|here| &here.arrows);
            let longest = arrows
                .filter(|a| a.kind == kind && matches!(a.drawn, Drawn::Arrow(_)))
                .map(|a| {
                    let Drawn::Arrow(way) = &a.drawn else {
                        unreachable!()
                    };
                    way[0].distance(way[1])
                })
                .fold(0.0, f64::max);
            assert!((40.0..200.0).contains(&longest), "{kind:?}: {longest}");
        }
    }
}

#[test]
fn momentum_and_force_need_metres_and_a_mass() {
    let mut s = followed(0..0);
    assert!(metres(&s).unwrap_err().contains("known length first"));
    Settings::set_mass(&mut s, FIRST, "1").unwrap();
    turn_all_on(&mut s);
    let kinds = |s: &Session| -> Vec<Kind> {
        let work = Work::of(s);
        work.at(9).unwrap().arrows.iter().map(|a| a.kind).collect()
    };
    assert_eq!(kinds(&s), [Kind::Velocity, Kind::Acceleration]);
    set_length(&mut s, "2");
    assert_eq!(kinds(&s), Kind::ALL);
    Settings::set_mass(&mut s, FIRST, "").unwrap();
    assert_eq!(kinds(&s), [Kind::Velocity, Kind::Acceleration]);
}

#[test]
fn a_mass_reads_as_people_type_it() {
    let read = |text: &str| {
        let mut session = session();
        Settings::set_mass(&mut session, FIRST, text).map(|()| mass(&session))
    };
    for (text, kilograms) in [
        ("0.058", 0.058),
        ("58 g", 0.058),
        ("8.2 g", 0.0082),
        ("0,2 kg", 0.2),
        ("250 mg", 0.00025),
    ] {
        assert_eq!(read(text), Ok(Some((kilograms, 0.0))), "{text}");
    }
    assert_eq!(read(" "), Ok(None));
    for text in [
        "0", "-1", "ball", "3 lb", "g", "inf", "nan", "1e400", "1,000 g",
    ] {
        let why = read(text).unwrap_err();
        assert!(why.ends_with('.'), "{text}: {why}");
    }
    let mut session = session();
    assert!(Settings::set_half(&mut session, FIRST, "1 g").is_err());
    Settings::set_mass(&mut session, FIRST, "58 g").unwrap();
    assert!(Settings::set_half(&mut session, FIRST, "58 g").is_err());
    Settings::set_half(&mut session, FIRST, "1 g").unwrap();
    assert!(Settings::set_mass(&mut session, FIRST, "1 g").is_err());
    assert_eq!(mass(&session), Some((0.058, 0.001)));
}

#[test]
fn a_mass_stays_with_its_object_and_so_do_the_arrows() {
    let mut s = thrown();
    Settings::set_mass(&mut s, FIRST, "200 g").unwrap();
    turn_all_on(&mut s);
    s.add_object();
    let second = s.chosen_object().number;
    assert!(Work::of(&s).all.is_empty());
    Settings::set_mass(&mut s, second, "0.5").unwrap();
    assert_eq!(mass(&s), Some((0.2, 0.0)));
    s.choose_object(0);
    assert_eq!(arrow(&s, 12, Kind::Force).found.size.value.round(), 2.0);
    s.remove_object(0);
    // That of the one that is gone goes with the next change.
    Settings::set_mass(&mut s, second, "0.6").unwrap();
    let masses = Settings::of(&s).unwrap().masses;
    assert_eq!(masses.len(), 1);
    assert_eq!((masses[0].object, masses[0].kilograms), (second, 0.6));
}

/// Worked out once, but anew when anything it depends on changes.
#[test]
fn what_is_kept_is_never_old() {
    let mut s = thrown();
    let mut tool = Arrows::default();
    let direction = |tool: &mut Arrows, s: &Session| {
        let here = tool.work(s).at(12).unwrap();
        here.arrows[0].found.direction.unwrap().value
    };
    let before = direction(&mut tool, &s);
    s.turn_axes(0.35);
    let turned = direction(&mut tool, &s);
    assert!((before - turned - 0.35f64.to_degrees()).abs() < 1e-6);
    s.settle();
    s.undo();
    assert_eq!(direction(&mut tool, &s), before);
    s.add_object();
    assert!(tool.work(&s).all.is_empty());
}

#[test]
fn what_makes_no_sense_in_a_file_is_refused_and_kept() {
    let mass = |kilograms, half| Mass {
        object: FIRST,
        kilograms,
        half,
    };
    let of = |masses| Settings {
        masses,
        ..Settings::default()
    };
    let long = |length| Settings {
        velocity: Look {
            is_on: true,
            length: Some(length),
        },
        ..Settings::default()
    };
    let many = (0..2000).map(|object| Mass {
        object,
        ..mass(1.0, 0.0)
    });
    for settings in [
        of(vec![mass(0.2, 0.0), mass(0.3, 0.0)]),
        of(vec![mass(-0.2, 0.0)]),
        of(vec![mass(0.2, 0.3)]),
        of(many.collect()),
        long(0.0),
        long(-1.0),
        long(1e-19),
    ] {
        let mut s = thrown();
        s.set_part(model::KEY, "test", &settings).unwrap();
        assert!(Arrows::default().why_not(&s).unwrap().ends_with('.'));
        assert!(Work::of(&s).all.is_empty());
        assert!(Settings::set_mass(&mut s, FIRST, "0.3").is_err());
        assert!(Settings::turn(&mut s, Kind::Force, true).is_err());
        assert_eq!(s.part(model::KEY), Ok(settings));
    }
    // As long and as short as a file may ask for, nothing breaks.
    for length in [1e-18, 1e18] {
        let mut s = thrown();
        s.set_part(model::KEY, "test", &long(length)).unwrap();
        let arrow = arrow(&s, 12, Kind::Velocity);
        assert!(words::remark(&arrow, (640, 480)).is_some(), "{arrow:?}");
        assert!(!words::length(Kind::Velocity, length, "m").contains("not known"));
    }
}

#[test]
fn a_part_from_a_later_version_is_left_as_it_is() {
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Later {
        velocity: Look,
        jerk: Look,
    }
    let mut s = thrown();
    let later = Later {
        jerk: Look {
            is_on: true,
            length: None,
        },
        ..Later::default()
    };
    s.set_part(model::KEY, "test", &later).unwrap();
    let before = s.project().clone();
    assert!(Arrows::default().why_not(&s).is_some());
    assert!(Settings::turn(&mut s, Kind::Force, true).is_err());
    assert_eq!(s.project(), &before);
}

/// The new mass is below the old ±, and right once the new ± is there.
#[test]
fn a_mass_and_its_uncertainty_are_taken_together() {
    let mut s = thrown();
    Settings::set_mass(&mut s, FIRST, "1").unwrap();
    Settings::set_half(&mut s, FIRST, "0.1").unwrap();
    let typed = |into, text: &str| Typed {
        into,
        object: FIRST,
        text: text.into(),
        refused: None,
    };
    let mut tool = Arrows {
        typed: vec![typed(Field::Mass, "0.05"), typed(Field::Half, "0.001")],
        ..Arrows::default()
    };
    tool.take_all(&mut s);
    assert!(tool.typed.is_empty());
    assert_eq!(mass(&s), Some((0.05, 0.001)));
    // What is still wrong stays in its box, with the reason.
    tool.typed = vec![typed(Field::Mass, "0.0005"), typed(Field::Half, "0.002")];
    tool.take_all(&mut s);
    assert_eq!(tool.typed.len(), 1);
    assert!(tool.typed[0].refused.is_some());
    assert_eq!(mass(&s), Some((0.05, 0.002)));
}

#[test]
fn what_was_typed_is_kept_on_leaving() {
    let mut s = thrown();
    let typed = |into, text: &str| Typed {
        into,
        object: FIRST,
        text: text.into(),
        refused: None,
    };
    let mut tool = Arrows {
        // The ± was typed first.
        typed: vec![typed(Field::Half, "1 g"), typed(Field::Mass, "58 g")],
        ..Arrows::default()
    };
    tool.leave(&mut s);
    assert_eq!(mass(&s), Some((0.058, 0.001)));
}

/// A long clip, with everything on.
#[test]
fn a_long_clip_is_worked_out_at_once() {
    let mut s = thrown();
    Settings::set_mass(&mut s, FIRST, "200 g").unwrap();
    turn_all_on(&mut s);
    Settings::set_every_frame(&mut s, true).unwrap();
    let start = std::time::Instant::now();
    for _ in 0..50 {
        assert_eq!(Work::of(&s).before(1000).len(), 60);
    }
    // 3000 points. It takes some hundredths of a second here.
    let took = start.elapsed();
    assert!(took.as_secs_f64() < 5.0, "{took:?}");
    println!("ARROWS {took:?}");
}
