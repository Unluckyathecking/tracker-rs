//! Numbers and words without a window.

use super::model::{Mass, Settings, Work, columns, metres, why_no_verdict};
use super::work::{G, Verdict};
use super::*;
use crate::model::Unit;
use crate::model::testing::{followed, place, session};
use tracker_core::analysis::Distance;
use tracker_core::geom::Point;

/// The number of the object that every clip begins with.
const FIRST: u32 = 0;

/// The object thrown upwards, at 100 pixels to the metre.
fn thrown() -> Session {
    let mut session = followed(0..0);
    set_length(&mut session);
    assert!(session.is_settled());
    session
}

fn set_length(session: &mut Session) {
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2".into();
    session.set_length();
}

fn weighed(mass: &str) -> Session {
    let mut session = thrown();
    Settings::set_mass(&mut session, FIRST, mass).unwrap();
    session
}

fn mass(session: &Session, object: u32) -> Option<(f64, f64)> {
    let mass = Settings::of(session).unwrap().mass(session, object)?;
    Some((mass.kilograms, mass.half))
}

fn names(session: &Session) -> Vec<String> {
    columns(session).into_iter().map(|c| c.name).collect()
}

#[test]
fn a_mass_reads_in_the_units_of_a_kitchen_scale() {
    let read = |text: &str| {
        let mut session = session();
        Settings::set_mass(&mut session, FIRST, text).map(|()| mass(&session, FIRST))
    };
    let right = [
        ("0.058", 0.058),
        ("58 g", 0.058),
        ("58g", 0.058),
        ("8.2 g", 0.0082),
        ("0,2 kg", 0.2),
        ("0,200", 0.2),
        ("250 mg", 0.00025),
        ("1.5 Kilograms", 1.5),
    ];
    for (text, kilograms) in right {
        assert_eq!(read(text), Ok(Some((kilograms, 0.0))), "{text}");
    }
    assert_eq!(read(" "), Ok(None));
    for text in [
        "0", "-1", "ball", "3 lb", "g", "inf", "nan", "1e400", "1,000 g",
    ] {
        let why = read(text).unwrap_err();
        assert!(why.ends_with('.'), "{text}: {why}");
    }
}

#[test]
fn the_error_of_a_mass_is_smaller_than_the_mass() {
    let mut session = session();
    assert!(Settings::set_half(&mut session, FIRST, "1 g").is_err());
    Settings::set_mass(&mut session, FIRST, "58 g").unwrap();
    Settings::set_half(&mut session, FIRST, "1 g").unwrap();
    assert_eq!(mass(&session, FIRST), Some((0.058, 0.001)));
    // Someone who forgot the unit.
    let why = Settings::set_half(&mut session, FIRST, "1").unwrap_err();
    assert!(why.contains("Type its unit too"), "{why}");
    assert!(Settings::set_mass(&mut session, FIRST, "0.5 g").is_err());
    assert_eq!(mass(&session, FIRST), Some((0.058, 0.001)));
    Settings::set_half(&mut session, FIRST, "").unwrap();
    assert_eq!(mass(&session, FIRST), Some((0.058, 0.0)));
    Settings::set_mass(&mut session, FIRST, "").unwrap();
    assert_eq!(mass(&session, FIRST), None);
    assert!(session.project().tools.is_empty(), "nothing is left behind");
}

#[test]
fn g_is_the_usual_one_unless_it_is_changed() {
    let mut session = session();
    let g = |session: &Session| Settings::of(session).unwrap().gravity();
    assert_eq!(g(&session), 9.81);
    for (text, value) in [("1.62", 1.62), ("9,8 m/s²", 9.8), ("", G), ("9.810", G)] {
        Settings::set_gravity(&mut session, text).unwrap();
        assert_eq!(g(&session), value, "{text}");
    }
    assert!(session.project().tools.is_empty());
    for text in ["0", "-9.81", "down"] {
        assert!(Settings::set_gravity(&mut session, text).is_err(), "{text}");
    }
}

#[test]
fn each_change_is_one_step_to_undo() {
    let mut session = weighed("58 g");
    // The same again is no change.
    Settings::set_mass(&mut session, FIRST, "0.058").unwrap();
    Settings::set_gravity(&mut session, "9.81").unwrap();
    Settings::set_half(&mut session, FIRST, "2 g").unwrap();
    assert_eq!(session.can_undo(), Some("mass of an object"));
    session.undo();
    assert_eq!(mass(&session, FIRST), Some((0.058, 0.0)));
    session.undo();
    assert_eq!(mass(&session, FIRST), None);
    session.redo();
    assert_eq!(mass(&session, FIRST), Some((0.058, 0.0)));
}

/// The numbers of the throw itself, by hand.
#[test]
fn a_throw_has_the_energies_that_it_should() {
    let session = weighed("0.2");
    let columns = columns(&session);
    let rows = &session.analysis().rows;
    let [kinetic, potential, sum] = &columns[..] else {
        panic!("{}", columns.len())
    };
    let origin = session
        .project()
        .calibration
        .origin
        .unwrap_or_else(|| place(0));
    let mut checked = 0;
    for (k, row) in rows.iter().enumerate() {
        let Some(found) = kinetic.value(k) else {
            continue;
        };
        let t = row.state.time;
        let (vx, vy) = (1.5, 5.0 - 9.81 * t);
        let height = (origin.y - place(row.frame).y) / 100.0;
        let real = [
            0.1 * (vx * vx + vy * vy),
            0.2 * 9.81 * height,
            0.1 * (vx * vx + vy * vy) + 0.2 * 9.81 * height,
        ];
        let read = [Some(found), potential.value(k), sum.value(k)];
        for (read, real) in read.into_iter().zip(real) {
            let read = read.expect("all three together");
            // The point that the axes start from is at zero, and nothing else is exact.
            let half = read.half().unwrap_or(0.0);
            assert!(
                (read.value() - real).abs() <= half + 1e-9,
                "{read:?} {real}"
            );
            assert!(half < 0.3 && (half > 0.0 || k == 0), "{read:?}");
        }
        checked += 1;
    }
    assert!(checked > 50, "{checked}");
    assert!(columns.iter().all(|column| column.unit == "J"));
    assert!(columns.iter().all(|column| column.len() == rows.len()));
}

#[test]
fn centimetres_give_the_same_joules() {
    let metres = weighed("0.2");
    let mut centimetres = followed(0..0);
    centimetres.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    centimetres.length_text = "200 cm".into();
    centimetres.set_length();
    assert_eq!(centimetres.analysis().unit, "cm");
    Settings::set_mass(&mut centimetres, FIRST, "200 g").unwrap();
    let (one, other) = (columns(&metres), columns(&centimetres));
    assert_eq!((one.len(), other.len()), (3, 3));
    for (one, other) in one.iter().zip(&other) {
        let (one, other) = (one.value(30).unwrap(), other.value(30).unwrap());
        assert!((one.value() - other.value()).abs() < 1e-9);
        assert!((one.half().unwrap() - other.half().unwrap()).abs() < 1e-9);
    }
}

#[test]
fn a_throw_without_air_cannot_be_said_to_change() {
    let session = weighed("0.2");
    let change = Work::of(&session).unwrap().change().unwrap();
    assert!(
        matches!(change.verdict, Verdict::CannotTell { most } if most > 0.0),
        "{change:?}"
    );
    assert_eq!(why_no_verdict(&session), None);
}

/// With g as on the moon the numbers do not fit, and that is no loss of energy.
#[test]
fn a_change_beyond_its_error_is_said_with_what_may_cause_it() {
    let mut session = weighed("0.2");
    Settings::set_gravity(&mut session, "1.62").unwrap();
    let change = Work::of(&session).unwrap().change().unwrap();
    assert!(
        matches!(change.verdict, Verdict::Rose | Verdict::Fell),
        "{change:?}"
    );
    assert!(words::verdict(change.verdict).contains("does not mean that energy was"));
}

#[test]
fn nothing_is_said_of_a_change_when_the_lengths_are_wrong() {
    let mut session = weighed("0.2");
    let (line, motion) = (2.5, 2.0);
    session
        .set_distance(Distance::Other { line, motion })
        .unwrap();
    assert!(why_no_verdict(&session).is_some());
    assert!(
        columns(&session)[0]
            .note
            .contains("every energy here is wrong")
    );
}

/// Only the ones where more is wrong than that the object moved fast.
#[test]
fn places_that_may_be_wrong_have_to_be_checked_first() {
    // It went out of sight, so the places before that are in doubt.
    let mut session = followed(40..60);
    set_length(&mut session);
    Settings::set_mass(&mut session, FIRST, "0.2").unwrap();
    assert!(model::has_to_check(&session) && !session.is_check_advice());
    let why = why_no_verdict(&session).unwrap();
    assert!(why.contains("Check them first"), "{why}");
}

#[test]
fn without_a_known_length_there_is_no_energy() {
    let mut session = followed(0..0);
    Settings::set_mass(&mut session, FIRST, "0.2").unwrap();
    let why = Energy::default().why_not(&session).unwrap();
    assert!(why.contains("Set a known length first"), "{why}");
    assert!(metres(&session).is_err() && columns(&session).is_empty());
    set_length(&mut session);
    assert_eq!(Energy::default().why_not(&session), None);
    assert_eq!(columns(&session).len(), 3);
}

/// Axes along a slope, until the user says that they put the camera right.
#[test]
fn turned_axes_have_no_potential_energy_unless_the_user_says_so() {
    let mut session = weighed("0.2");
    assert_eq!(names(&session).len(), 3);
    session.turn_axes(0.3);
    session.settle();
    assert_eq!(names(&session), ["Kinetic energy"]);
    assert!(columns(&session)[0].note.contains("no potential energy"));
    assert_eq!(Work::of(&session).unwrap().change(), None);

    Settings::set_upright(&mut session, true).unwrap();
    assert_eq!(names(&session).len(), 3);
    // That was said of these axes, and not of others.
    session.turn_axes(0.5);
    session.settle();
    assert_eq!(names(&session), ["Kinetic energy"]);

    session.turn_axes(0.0);
    session.settle();
    assert_eq!(names(&session).len(), 3);
    // A clip from above.
    Settings::set_upright(&mut session, false).unwrap();
    assert_eq!(names(&session), ["Kinetic energy"]);
}

/// Its sides may run along a slope, and then the axes do too.
#[test]
fn along_a_rectangle_the_user_says_whether_y_is_up() {
    let mut session = weighed("0.2");
    let corners = [
        (100.0, 400.0),
        (400.0, 380.0),
        (390.0, 120.0),
        (110.0, 100.0),
    ];
    let mut corners = corners.map(|(x, y)| Point::new(x, y));
    let set = |session: &mut Session, corners| {
        session
            .set_rectangle(corners, (1.0, 0.9), Unit::Metres)
            .unwrap();
        session.settle();
    };
    set(&mut session, corners);
    assert_eq!(session.project().calibration.angle, 0.0);
    assert_eq!(names(&session), ["Kinetic energy"]);
    Settings::set_upright(&mut session, true).unwrap();
    assert_eq!(names(&session).len(), 3);
    // That was said of this one, and not of another.
    corners[2].x -= 30.0;
    set(&mut session, corners);
    assert_eq!(names(&session), ["Kinetic energy"]);
    session.undo();
    assert_eq!(names(&session).len(), 3);
    Settings::set_upright(&mut session, false).unwrap();
    assert_eq!(names(&session), ["Kinetic energy"]);
}

#[test]
fn a_mass_stays_with_its_object() {
    let mut session = weighed("0.2");
    session.add_object();
    let second = session.chosen_object().number;
    assert_eq!(mass(&session, second), None);
    assert!(columns(&session).is_empty());
    Settings::set_mass(&mut session, second, "0.5").unwrap();
    assert_eq!(mass(&session, FIRST), Some((0.2, 0.0)));
    session.choose_object(0);
    assert_eq!(Work::of(&session).unwrap().mass.kilograms, 0.2);
    // The number of the second object is not its place.
    session.remove_object(0);
    assert_eq!(session.chosen_object().number, second);
    assert_eq!(mass(&session, second), Some((0.5, 0.0)));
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
    let bad = [
        of(vec![mass(0.2, 0.0), mass(0.3, 0.0)]),
        of(vec![mass(-0.2, 0.0)]),
        of(vec![mass(0.2, 0.3)]),
        Settings {
            gravity: Some(-9.81),
            ..of(vec![mass(0.2, 0.0)])
        },
    ];
    for settings in bad {
        let mut session = thrown();
        session.set_part(model::KEY, "test", &settings).unwrap();
        assert!(Energy::default().why_not(&session).is_some());
        assert!(columns(&session).is_empty());
        assert!(Settings::set_mass(&mut session, FIRST, "0.3").is_err());
        assert_eq!(session.part(model::KEY), Ok(settings));
    }
}

#[test]
fn a_part_from_a_later_version_is_left_as_it_is() {
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Later {
        masses: Vec<Mass>,
        spin: f64,
    }
    let mut session = thrown();
    let later = Later {
        masses: Vec::new(),
        spin: 2.0,
    };
    session.set_part(model::KEY, "test", &later).unwrap();
    let before = session.project().clone();
    assert!(Energy::default().why_not(&session).is_some());
    assert!(Settings::set_mass(&mut session, FIRST, "0.3").is_err());
    assert!(Settings::set_upright(&mut session, false).is_err());
    assert_eq!(session.project(), &before);
}

#[test]
fn what_was_typed_is_kept_on_leaving_and_goes_to_its_own_object() {
    let mut session = thrown();
    session.add_object();
    let typed = |into, text: &str| Typed {
        into,
        object: FIRST,
        text: text.into(),
        refused: None,
    };
    let mut tool = Energy {
        // The ± was typed first.
        typed: vec![typed(Field::Half, "1 g"), typed(Field::Mass, "58 g")],
        problem: None,
    };
    tool.leave(&mut session);
    assert_eq!(mass(&session, FIRST), Some((0.058, 0.001)));
    assert_eq!(mass(&session, session.chosen_object().number), None);

    // A mass below the ± from before is right once the new ± is there.
    tool.typed = vec![typed(Field::Mass, "0.5 g"), typed(Field::Half, "0.1 g")];
    tool.leave(&mut session);
    let (value, half) = mass(&session, FIRST).unwrap();
    assert!((value - 0.0005).abs() < 1e-12 && (half - 0.0001).abs() < 1e-12);

    // It may be gone by then.
    tool.typed = vec![typed(Field::Mass, "99 g")];
    session.remove_object(0);
    let before = session.project().clone();
    tool.leave(&mut session);
    assert_eq!(session.project(), &before);
}

/// Nobody knows it in metres per minute squared, and 9.81 of those is next to nothing.
#[test]
fn g_is_always_in_metres_per_second_squared() {
    use tracker_core::notation::{Notation, Time, Units, within};
    for time in Time::ALL {
        let units = Units {
            time,
            ..Units::default()
        };
        let style = Default::default();
        within(Notation { units, style }, || {
            let mut session = weighed("58 g");
            session
                .set_part(tracker_core::project::UNITS, "units", &units)
                .unwrap();
            Settings::set_gravity(&mut session, "1.62").unwrap();
            let settings = Settings::of(&session).unwrap();
            assert_eq!(settings.gravity(), 1.62, "{time:?}");
            assert_eq!(words::gravity(&settings), "1.62");
            assert_eq!(words::gravity(&Settings::default()), "9.81");
            // What an error gives as an example can be typed.
            let why = Settings::set_gravity(&mut session, "no").unwrap_err();
            assert!(why.contains("9.81"), "{why}");
            Settings::set_gravity(&mut session, "9.81").unwrap();
        });
    }
}

#[test]
fn only_a_bounce_that_is_not_marked_is_a_reason_for_doubt() {
    for text in [words::NOT_COVERED, words::NOT_COVERED_KINETIC] {
        assert!(text.contains("bounce that is not marked"), "{text}");
    }
}
