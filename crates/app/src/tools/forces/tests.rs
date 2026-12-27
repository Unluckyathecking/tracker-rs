//! What the force diagram does without a window.

use super::model::{KEY, Start};
use super::*;
use crate::model::testing::session;
use serde::{Deserialize, Serialize};
use tracker_core::calibration::Scale;

const START: Point = Point::new(300.0, 200.0);

fn diagram(session: &Session) -> Diagram {
    Diagram::of(session).unwrap()
}

/// A tool that has put in these, each with its tip here, all from the same start.
fn drawn(session: &mut Session, tips: &[(f64, f64)]) -> Forces {
    let mut tool = Forces::default();
    for (x, y) in tips {
        tool.add(session, 0, START, Point::new(*x, *y));
        assert_eq!(tool.problem, None);
    }
    tool
}

fn typed(tool: &mut Forces, session: &mut Session, number: u32, into: Field, text: &str) {
    let text = text.into();
    tool.typed.push(Typed {
        number,
        into,
        text,
        refused: None,
    });
    tool.take_all(session);
}

fn sum(session: &Session) -> sum::Sum {
    View::of(session, 0).unwrap().sum.unwrap()
}

/// Change the calibration, as the axes and the camera correction do.
fn calibrated(change: impl FnOnce(&mut tracker_core::calibration::Calibration)) -> Session {
    let mut opened = crate::model::testing::opened();
    change(&mut opened.project.calibration);
    Session::new(opened)
}

/// Seen from below, so that what is farther away is smaller.
fn tilted() -> Session {
    calibrated(|calibration| {
        let corners = [
            (100.0, 460.0),
            (540.0, 460.0),
            (420.0, 160.0),
            (220.0, 160.0),
        ];
        calibration.scale = Some(Scale::Rectangle {
            corners: corners.map(|(x, y)| Point::new(x, y)),
            width: 2.0,
            height: 2.0,
        });
    })
}

#[test]
fn a_force_is_as_large_as_it_is_drawn() {
    let mut session = session();
    // 20 pixels stand for 1 N in a picture 480 high.
    let mut tool = drawn(&mut session, &[(300.0, 300.0), (380.0, 200.0)]);
    let all = diagram(&session).all;
    assert_eq!((all[0].size, all[0].turn), (5.0, 270.0));
    assert_eq!((all[1].size, all[1].turn), (4.0, 0.0));
    assert_eq!((all[0].unit.as_str(), all[0].half), ("N", None));
    let found = sum(&session);
    assert!((found.size.value - 41f64.sqrt()).abs() < 1e-9);
    assert_eq!(found.size.sigma, 0.0);
    // A slip is no force.
    tool.add(&mut session, 0, START, Point::new(301.0, 201.0));
    assert_eq!(diagram(&session).all.len(), 2);
}

#[test]
fn tip_to_tail_ends_where_the_sum_does() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(300.0, 300.0), (380.0, 200.0)]);
    let from_point = View::of(&session, 0).unwrap();
    tool.edit(&mut session, "", |d| d.tip_to_tail = true);
    let chain = View::of(&session, 0).unwrap();
    let end = |way: &Option<Vec<Point>>| *way.as_ref().unwrap().last().unwrap();
    let corner = Point::new(380.0, 300.0);
    assert!(end(&from_point.shown[1].way).distance(Point::new(380.0, 200.0)) < 1e-6);
    assert!(end(&chain.shown[1].way).distance(corner) < 1e-6);
    for view in [&from_point, &chain] {
        assert!(end(&view.sum_way).distance(corner) < 1e-6);
    }
    // The next one goes on from there.
    tool.add(&mut session, 0, START, START);
    let closed = View::of(&session, 0).unwrap();
    assert_eq!(closed.shown.len(), 3);
    assert!(closed.sum.unwrap().size.value < 0.02);
}

#[test]
fn a_size_and_its_uncertainty_can_be_typed_in_any_order() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(300.0, 300.0), (380.0, 200.0)]);
    // The ± is larger than the size that is there still.
    for (into, text) in [(Field::Half, "8"), (Field::Size, "120")] {
        typed(&mut tool, &mut session, 1, into, text);
        assert!(tool.typed.is_empty());
    }
    let first = diagram(&session).all[0].clone();
    assert_eq!((first.size, first.half), (120.0, Some(8.0)));
    let found = sum(&session);
    assert!(found.size.sigma > 0.0 && found.parts[0].sigma == 0.0);
    // All at once, with the unit in the box of the size.
    for (into, text) in [(Field::Half, "0.3 kN"), (Field::Size, "4 kN")] {
        tool.typed.push(Typed {
            number: 2,
            into,
            text: text.into(),
            refused: None,
        });
    }
    tool.take_all(&mut session);
    assert!(tool.typed.is_empty());
    let second = diagram(&session).all[1].clone();
    assert_eq!((second.size, second.half), (4.0, Some(0.3)));
    // Newtons and kilonewtons are not added as if they were the same.
    let why = View::of(&session, 0).unwrap().sum.unwrap_err();
    assert!(
        why.contains("Force 1 is in N and Force 2 is in kN"),
        "{why}"
    );
    typed(&mut tool, &mut session, 1, Field::Unit, "kN");
    assert!(View::of(&session, 0).unwrap().sum.is_ok());
    typed(&mut tool, &mut session, 1, Field::Half, "");
    typed(&mut tool, &mut session, 2, Field::Half, "0");
    assert_eq!(sum(&session).size.sigma, 0.0);
}

#[test]
fn what_cannot_be_read_stays_and_changes_nothing() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(300.0, 300.0)]);
    let before = session.project().clone();
    for (into, text) in [
        (Field::Name, " "),
        (Field::Name, "Much too long a name for any force"),
        (Field::Unit, ""),
        (Field::Size, "0"),
        (Field::Size, "ten"),
        (Field::Half, "-1"),
        (Field::Direction, "up"),
    ] {
        typed(&mut tool, &mut session, 1, into, text);
        assert_eq!(tool.typed.len(), 1, "{text}");
        assert!(tool.typed[0].refused.as_ref().unwrap().ends_with('.'));
        assert_eq!(session.project(), &before);
        tool.typed.clear();
    }
    // One that is gone needs nothing.
    typed(&mut tool, &mut session, 9, Field::Size, "3");
    assert!(tool.typed.is_empty() && session.project() == &before);
}

#[test]
fn turned_axes_change_the_directions_and_not_the_arrows() {
    let mut session = calibrated(|c| c.angle = 30f64.to_radians());
    let mut tool = drawn(&mut session, &[(300.0, 300.0)]);
    let weight = diagram(&session).all[0].clone();
    // Down in the picture is 240° from axes that are turned by 30°.
    assert_eq!(weight.direction(&session), 240.0);
    let [x, y] = sum(&session).parts;
    assert!((x.value + 2.5).abs() < 1e-9 && (y.value + 5.0 * 0.75f64.sqrt()).abs() < 1e-9);
    // Along x is along the turned axis.
    typed(&mut tool, &mut session, 1, Field::Direction, "0");
    let view = View::of(&session, 0).unwrap();
    let tip = view.shown[0].way.as_ref().unwrap()[1];
    let along = Point::new(100.0 * 0.75f64.sqrt(), -50.0);
    assert!((tip - START).distance(along) < 1e-6, "{tip:?}");
    assert_eq!(diagram(&session).all[0].direction(&session), 0.0);
    typed(&mut tool, &mut session, 1, Field::Direction, "-90");
    assert_eq!(diagram(&session).all[0].direction(&session), 270.0);
}

/// Of a surface seen at a slant, a right angle is not one in the picture.
#[test]
fn with_a_corrected_camera_directions_are_those_on_the_surface() {
    let mut session = tilted();
    let mapping = session.project().mapping().unwrap();
    let from = Point::new(180.0, 400.0);
    let world = mapping.to_world(from);
    let mut tool = Forces::default();
    let tip = mapping.to_pixel(world + Point::new(0.3, 0.4));
    tool.add(&mut session, 0, from, tip);
    let force = diagram(&session).all[0].clone();
    assert!((force.turn - 53.13).abs() < 0.1, "{force:?}");
    // In the picture it points elsewhere.
    let seen = -(tip.y - from.y).atan2(tip.x - from.x).to_degrees();
    assert!((seen - 53.13).abs() > 3.0, "{seen}");
    // Typed ones go along the axes of the surface.
    for (direction, along) in [("0", Point::new(1.0, 0.0)), ("90", Point::new(0.0, 1.0))] {
        typed(&mut tool, &mut session, 1, Field::Direction, direction);
        let view = View::of(&session, 0).unwrap();
        let tip = view.shown[0].way.as_ref().unwrap()[1];
        let way = mapping.to_world(tip) - world;
        let off = way * (1.0 / way.length()) - along;
        assert!(off.length() < 1e-6, "{way:?}");
    }
    // Far down is the camera, behind which there is nothing to draw on.
    typed(&mut tool, &mut session, 1, Field::Direction, "270");
    typed(&mut tool, &mut session, 1, Field::Size, "5000");
    let view = View::of(&session, 0).unwrap();
    assert!(view.shown[0].way.is_none());
    let said = words::remark(&session, &view.shown[0]).unwrap();
    assert!(said.contains("cannot be drawn"), "{said}");
    let to = fitting(&session, &view).unwrap();
    tool.edit(&mut session, "", |d| d.length = Some(to));
    assert!(View::of(&session, 0).unwrap().fits(&session));
}

#[test]
fn places_off_the_surface_are_refused_in_words() {
    // So strong a slant that the horizon is in the picture.
    let mut session = calibrated(|calibration| {
        let corners = [
            (20.0, 470.0),
            (620.0, 470.0),
            (360.0, 220.0),
            (280.0, 220.0),
        ];
        calibration.scale = Some(Scale::Rectangle {
            corners: corners.map(|(x, y)| Point::new(x, y)),
            width: 1.0,
            height: 3.0,
        });
    });
    let mut tool = Forces::default();
    let (on, off) = (Point::new(320.0, 400.0), Point::new(320.0, 20.0));
    tool.add(&mut session, 0, off, on);
    assert!(
        tool.problem
            .as_ref()
            .unwrap()
            .contains("Choose a place on that surface")
    );
    tool.add(&mut session, 0, on, off);
    assert!(tool.problem.is_some());
    assert!(diagram(&session).all.is_empty());
    tool.add(&mut session, 0, on, Point::new(400.0, 400.0));
    assert_eq!(tool.problem, None);
    // Moved there, the forces are not drawn, and can be moved back.
    let mut moved = diagram(&session);
    moved.move_start(&session, 0, off);
    session.set_part(KEY, "", &moved).unwrap();
    let view = View::of(&session, 0).unwrap();
    assert!(view.plane.unwrap().is_err() && view.shown[0].way.is_none());
}

/// A lens that bends straight edges bends the arrows too.
#[test]
fn a_bent_picture_has_bent_arrows() {
    let mut session = calibrated(|c| c.lens.bulge = -0.2);
    let mut tool = Forces::default();
    tool.add(
        &mut session,
        0,
        Point::new(80.0, 60.0),
        Point::new(560.0, 60.0),
    );
    let view = View::of(&session, 0).unwrap();
    let way = view.shown[0].way.as_ref().unwrap();
    assert!(way.len() > 2 && way[way.len() - 1].distance(Point::new(560.0, 60.0)) < 1.0);
    assert!((way[8].y - 60.0).abs() > 5.0, "{:?}", way[8]);
}

#[test]
fn a_force_is_in_one_frame_or_in_all() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(300.0, 300.0)]);
    tool.is_only_here = true;
    tool.add(&mut session, 7, START, Point::new(380.0, 200.0));
    let count = |session: &Session, frame| View::of(session, frame).unwrap().shown.len();
    assert_eq!([0, 7, 8].map(|frame| count(&session, frame)), [1, 2, 1]);
    // What is moved there stays in the other frames.
    let mut moved = diagram(&session);
    moved.move_start(&session, 7, Point::new(100.0, 100.0));
    let start = |d: &Diagram, frame| d.start_at(frame).unwrap();
    assert_eq!((start(&moved, 7).x, start(&moved, 8)), (100.0, START));
    // The first one now for that frame only, and then the other for all.
    moved.keep_to(1, 7, true);
    assert_eq!((moved.start_at(8), moved.starts.len()), (None, 1));
    moved.keep_to(2, 7, false);
    assert_eq!(start(&moved, 8).x, 100.0);
    assert_eq!(moved.starts.len(), 2);
    session.set_part(KEY, "", &moved).unwrap();
    assert_eq!([7, 8].map(|frame| count(&session, frame)), [2, 1]);
    moved.delete(1);
    moved.delete(2);
    assert_eq!(moved, Diagram::default());
}

#[test]
fn a_drag_is_one_step_to_undo_and_no_digits_are_made_up() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(300.0, 300.0)]);
    let before = diagram(&session);
    let view = View::of(&session, 0).unwrap();
    let plane = view.plane.unwrap().unwrap();
    for x in 0..40 {
        let tip = Point::new(300.0 + f64::from(x), 280.0);
        tool.drag_tip(&mut session, &plane, view.next, tip, (1, view.length));
    }
    session.settle();
    let force = diagram(&session).all[0].clone();
    assert!(force.size.to_string().len() <= 4 && force.turn.to_string().len() <= 5);
    assert!(
        (force.size - 80f64.hypot(39.0) / 20.0).abs() < 0.01,
        "{force:?}"
    );
    // Back onto the start is no force, so the last one stays.
    tool.drag_tip(&mut session, &plane, view.next, START, (1, view.length));
    assert_eq!(diagram(&session).all[0], force);
    session.undo();
    assert_eq!(diagram(&session), before);
}

#[test]
fn the_picture_is_filled_and_not_left() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(300.0, 300.0), (380.0, 200.0)]);
    for size in ["700", "0.002"] {
        typed(&mut tool, &mut session, 1, Field::Size, size);
        typed(&mut tool, &mut session, 2, Field::Size, size);
        let view = View::of(&session, 0).unwrap();
        let to = fitting(&session, &view).unwrap();
        let mut fitted = view.diagram.clone();
        fitted.length = Some(to);
        assert!(View::with(&session, fitted.clone(), 0).fits(&session));
        fitted.length = Some(steps::longer(to));
        assert!(!View::with(&session, fitted, 0).fits(&session));
    }
}

#[test]
fn there_is_a_most() {
    let mut session = session();
    let mut tool = Forces::default();
    for _ in 0..60 {
        tool.add(&mut session, 0, START, Point::new(300.0, 300.0));
    }
    assert_eq!(tool.problem, None);
    tool.add(&mut session, 0, START, Point::new(300.0, 300.0));
    assert!(tool.problem.unwrap().contains("no room"));
}

#[test]
fn a_part_from_a_file_that_makes_no_sense_is_refused_and_kept() {
    let mut sound = session();
    drawn(&mut sound, &[(300.0, 300.0), (380.0, 200.0)]);
    let sound = diagram(&sound);
    let damages: [fn(&mut Diagram); 17] = [
        |d| d.all[0].size = 0.0,
        |d| d.all[0].size = -5.0,
        |d| d.all[0].size = 1e12,
        |d| d.all[0].half = Some(0.0),
        |d| d.all[0].half = Some(-1.0),
        |d| d.all[0].half = Some(1e12),
        |d| d.all[0].turn = 360.0,
        |d| d.all[0].turn = -1.0,
        |d| d.all[0].frame = Some(60),
        |d| d.all[0].name = "  ".into(),
        |d| d.all[0].name = "x".repeat(31),
        |d| d.all[0].unit = "x".repeat(13),
        |d| d.all[1].number = 1,
        |d| d.starts.clear(),
        |d| d.starts[0].at.x = 1e9,
        |d| {
            d.starts.push(Start {
                frame: Some(3),
                at: START,
            })
        },
        |d| d.length = Some(-20.0),
    ];
    for (n, damage) in damages.into_iter().enumerate() {
        let mut damaged = sound.clone();
        damage(&mut damaged);
        let mut session = session();
        session.set_part(KEY, "", &damaged).unwrap();
        let before = session.project().clone();
        let mut tool = Forces::default();
        let why = tool.why_not(&session).unwrap_or_else(|| panic!("{n}"));
        assert!(why.ends_with("so they are not shown."), "{why}");
        tool.add(&mut session, 0, START, Point::new(300.0, 300.0));
        tool.edit(&mut session, "", |d| d.delete(1));
        assert!(tool.problem.is_some());
        tool.leave(&mut session);
        assert_eq!(session.project(), &before);
    }
}

#[test]
fn a_part_from_a_later_version_is_left_as_it_is() {
    #[derive(Default, PartialEq, Serialize, Deserialize)]
    struct Later {
        all: Vec<Force>,
        starts: Vec<Start>,
        tip_to_tail: bool,
        hides_sum: bool,
        goes_away: bool,
        length: Option<f64>,
        colours: Vec<String>,
    }
    let mut session = session();
    let later = Later {
        colours: vec!["red".into()],
        ..Later::default()
    };
    session.set_part(KEY, "", &later).unwrap();
    let before = session.project().clone();
    let mut tool = Forces::default();
    assert!(tool.why_not(&session).is_some());
    tool.edit(&mut session, "", |d| d.tip_to_tail = true);
    assert!(tool.problem.is_some());
    assert_eq!(session.project(), &before);
}

/// It is worked out once, and again only after a change or in another frame.
#[test]
fn nothing_is_worked_out_twice() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(300.0, 300.0)]);
    let first = tool.view(&session, 0).unwrap();
    assert!(Rc::ptr_eq(&first, &tool.view(&session, 0).unwrap()));
    assert!(!Rc::ptr_eq(&first, &tool.view(&session, 1).unwrap()));
    let first = tool.view(&session, 0).unwrap();
    session.undo();
    assert!(!Rc::ptr_eq(&first, &tool.view(&session, 0).unwrap()));
}

#[test]
fn sums_keep_every_place_that_was_typed() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(400.0, 200.0), (380.0, 200.0)]);
    let mut says = |a: &str, b: &str| {
        typed(&mut tool, &mut session, 1, Field::Size, a);
        typed(&mut tool, &mut session, 2, Field::Size, b);
        let view = View::of(&session, 0).unwrap();
        let sum = view.sum.as_ref().unwrap();
        words::size(&view, sum, "N").replace('\u{a0}', " ")
    };
    assert_eq!(says("15000", "12"), "Sum: 15012 N at 0°");
    assert_eq!(says("1234567", "0.25"), "Sum: 1234567.25 N at 0°");
    assert_eq!(says("0.1", "0.2"), "Sum: 0.3 N at 0°");
    typed(&mut tool, &mut session, 2, Field::Direction, "90");
    let view = View::of(&session, 0).unwrap();
    let parts = words::parts(&view, view.sum.as_ref().unwrap(), "N");
    assert_eq!(
        parts.replace('\u{a0}', " "),
        "Along x: 0.1 N\nAlong y: 0.2 N"
    );
}

#[test]
fn a_new_unit_takes_the_old_uncertainty_away() {
    let mut session = session();
    let mut tool = drawn(&mut session, &[(400.0, 200.0)]);
    typed(&mut tool, &mut session, 1, Field::Half, "0.2");
    // The same unit again changes nothing.
    typed(&mut tool, &mut session, 1, Field::Size, "5 N");
    assert_eq!(diagram(&session).all[0].half, Some(0.2));
    assert_eq!(tool.problem, None);
    typed(&mut tool, &mut session, 1, Field::Size, "0.005 kN");
    let force = diagram(&session).all[0].clone();
    assert_eq!((force.unit.as_str(), force.half), ("kN", None));
    assert!(tool.problem.unwrap().contains("type the ± again"));
}

#[test]
fn no_scale_makes_a_force_that_cannot_be_read_again() {
    for length in [*steps::RANGE.start(), *steps::RANGE.end()] {
        let mut session = session();
        let mut tool = Forces::default();
        tool.edit(&mut session, "", |d| d.length = Some(length));
        tool.add(&mut session, 0, START, Point::new(400.0, 200.0));
        assert!(tool.problem.as_ref().unwrap().contains("out of range"));
        let view = tool.view(&session, 0).unwrap();
        tool.add_usual(&mut session, &view);
        assert_eq!(tool.problem, None);
        assert_eq!(diagram(&session).all.len(), 1);
    }
}
