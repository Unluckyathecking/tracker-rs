use super::model::{colour_name, encoding, widest};
use super::*;
use crate::model::testing::session;
use serde::{Deserialize, Serialize};
use std::time::Instant;
use tracker_core::image::Yuv;

fn at(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn marks(session: &Session) -> Marks {
    Marks::of(session).unwrap()
}

/// A picture of the clip's size, grey by a formula of the place.
fn picture(session: &Session, grey: impl Fn(f64, f64) -> f64) -> Yuv {
    let (w, h) = (session.clip.width, session.clip.height);
    let mut data = vec![128; Yuv::byte_len(w, h)];
    for y in 0..h {
        for x in 0..w {
            let value = grey(x as f64 + 0.5, y as f64 + 0.5);
            data[y * w + x] = (16.0 + value * 219.0 / 255.0).round() as u8;
        }
    }
    Yuv::new(w, h, data).unwrap()
}

fn look(session: &Session, image: &Yuv) -> fringes::Seen {
    let marks = marks(session);
    let which = Which {
        frame: 0,
        line: marks.lines[0],
        colour: marks.colour,
        revision: session.revision(),
    };
    fringes::Ask::new(session, which).look(image).unwrap()
}

#[test]
fn fringes_are_as_far_apart_as_the_scale_says() {
    let mut session = session();
    // 200 pixels are 10 cm.
    session.draw_line(at(50.0, 100.0), at(50.0, 300.0));
    session.length_text = "0.1".into();
    session.set_length();
    Marks::add_line(&mut session, at(100.0, 240.0), at(500.0, 240.0)).unwrap();
    let each = 41.3;
    let wave = |x: f64, _| 120.0 + 80.0 * (std::f64::consts::TAU * x / each).cos();
    let seen = look(&session, &picture(&session, wave));
    let Some(fringes::Spacing::Even {
        each: found,
        has_missing,
    }) = seen.spacing()
    else {
        panic!("{:?}", seen.spacing());
    };
    let real = each / 2.0;
    assert_eq!((seen.unit.as_str(), has_missing), ("mm", false));
    assert!(
        (found.value - real).abs() < 1.96 * found.sigma,
        "{found:?} for {real}"
    );
    // The scale is placed to about a pixel in 200, and far worse than the fringes.
    assert!(found.sigma > 0.002 * real && found.sigma < 0.02 * real);
    assert_eq!(seen.gaps().len() + 1, seen.places().len());
    for (k, at) in seen.pixels().iter().enumerate() {
        let middle = each * (k + 3) as f64;
        assert!((at.x - middle).abs() < 0.3 && (at.y - 240.0).abs() < 1e-9);
    }
}

/// A slope this wide is the most work that a line can be for its length.
#[test]
fn the_longest_line_is_read_in_a_reasonable_time() {
    let mut session = session();
    Marks::add_line(&mut session, at(0.0, 0.0), at(640.0, 480.0)).unwrap();
    let hill =
        |x: f64, y: f64| 20.0 + 200.0 * (-((x - 320.0).hypot(y - 240.0) / 150.0).powi(2)).exp();
    let image = picture(&session, hill);
    let start = Instant::now();
    let seen = look(&session, &image);
    assert_eq!(seen.places().len(), 1);
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

#[test]
fn each_change_is_one_step_to_undo() {
    let mut session = session();
    Marks::add_line(&mut session, at(10.0, 10.0), at(90.0, 10.0)).unwrap();
    let corners = (at(10.0, 20.0), at(60.0, 70.0));
    Marks::add_region(&mut session, Shape::Ellipse, corners.0, corners.1).unwrap();
    let drawn = marks(&session);
    for x in 1..5 {
        let to = at(100.0 + f64::from(x), 50.0);
        Marks::move_line(
            &mut session,
            Strip {
                to,
                ..drawn.lines[0]
            },
        )
        .unwrap();
    }
    session.settle();
    Marks::look_at(&mut session, Channel::Red).unwrap();
    Marks::delete(&mut session, Item::Region(1)).unwrap();
    assert!(marks(&session).regions.is_empty());
    session.undo();
    assert_eq!(marks(&session).regions, drawn.regions);
    session.undo();
    assert_eq!(marks(&session).colour, Channel::Overall);
    assert_eq!(marks(&session).lines[0].to, at(104.0, 50.0));
    session.undo();
    assert_eq!(marks(&session), drawn);
    session.undo();
    session.undo();
    assert!(marks(&session).items().is_empty() && session.can_undo().is_none());
}

#[test]
fn slips_draw_nothing_and_there_is_a_most() {
    let mut session = session();
    let a = at(10.0, 10.0);
    assert_eq!(Marks::add_line(&mut session, a, at(11.0, 10.0)), Ok(None));
    let flat = Marks::add_region(&mut session, Shape::Rectangle, a, at(90.0, 11.0));
    assert_eq!(flat, Ok(None));
    assert!(session.can_undo().is_none());
    for number in 1..=8 {
        let line = Marks::add_line(&mut session, a, at(50.0, 50.0));
        assert_eq!(line, Ok(Some(Item::Line(number))));
        let region = Marks::add_region(&mut session, Shape::Rectangle, a, at(50.0, 50.0));
        assert_eq!(region, Ok(Some(Item::Region(number))));
    }
    assert!(Marks::add_line(&mut session, a, at(50.0, 50.0)).is_err());
    assert!(Marks::add_region(&mut session, Shape::Ellipse, a, at(50.0, 50.0)).is_err());
    // A number is not used again while a later one is there.
    Marks::delete(&mut session, Item::Line(3)).unwrap();
    let next = Marks::add_line(&mut session, a, at(50.0, 50.0));
    assert_eq!(next, Ok(Some(Item::Line(9))));
}

#[test]
fn an_end_cannot_be_moved_off_the_picture_or_onto_the_other() {
    let mut session = session();
    let (from, to) = (at(10.0, 10.0), at(90.0, 10.0));
    Marks::add_line(&mut session, from, to).unwrap();
    let line = marks(&session).lines[0];
    Marks::move_line(&mut session, Strip { to: from, ..line }).unwrap();
    assert_eq!(marks(&session).lines[0], line);
    let to = at(900.0, -5.0);
    Marks::move_line(&mut session, Strip { to, ..line }).unwrap();
    assert_eq!(marks(&session).lines[0].to, at(640.0, 0.0));
    Marks::widen(&mut session, line, 1e9).unwrap();
    assert_eq!(marks(&session).lines[0].width, widest(&session));
}

#[test]
fn numbers_from_a_file_that_make_no_sense_are_refused_and_kept() {
    let line = |number, x, width| Strip {
        number,
        from: at(10.0, 10.0),
        to: at(x, 10.0),
        width,
    };
    let region = |number, x, y| Patch {
        number,
        shape: Shape::Ellipse,
        a: at(10.0, 10.0),
        b: at(x, y),
    };
    let lines = |lines| Marks {
        lines,
        ..Marks::default()
    };
    let regions = |regions| Marks {
        regions,
        ..Marks::default()
    };
    for damaged in [
        lines(vec![line(1, 1e6, 5.0)]),
        lines(vec![line(1, -5.0, 5.0)]),
        lines(vec![line(1, 50.0, 0.0)]),
        lines(vec![line(1, 50.0, -3.0)]),
        lines(vec![line(1, 50.0, 1e9)]),
        lines(vec![line(0, 50.0, 5.0)]),
        lines(vec![line(2, 50.0, 5.0), line(2, 60.0, 5.0)]),
        lines((1..=9).map(|n| line(n, 50.0, 5.0)).collect()),
        regions(vec![region(1, 10.0, 50.0)]),
        regions(vec![region(1, 50.0, 1e9)]),
        regions(vec![region(2, 50.0, 50.0), region(1, 50.0, 50.0)]),
        regions((1..=9).map(|n| region(n, 50.0, 50.0)).collect()),
    ] {
        let mut session = session();
        session.set_part(KEY, "", &damaged).unwrap();
        let before = session.project().clone();
        assert!(Marks::of(&session).is_err(), "{damaged:?}");
        let tool = Brightness::default();
        assert!(tool.why_not(&session).is_some() && tool.columns(&session).is_empty());
        let (a, b) = (at(10.0, 10.0), at(50.0, 50.0));
        assert!(Marks::add_line(&mut session, a, b).is_err());
        assert!(Marks::add_region(&mut session, Shape::Rectangle, a, b).is_err());
        assert!(Marks::look_at(&mut session, Channel::Red).is_err());
        assert_eq!(session.project(), &before);
    }
}

/// Such as one that has a scale of wavelengths on a line.
#[test]
fn a_line_from_a_later_version_is_left_as_it_is() {
    #[derive(Default, PartialEq, Serialize, Deserialize)]
    struct Later {
        colour: Channel,
        lines: Vec<LaterLine>,
        regions: Vec<Patch>,
    }
    #[derive(PartialEq, Serialize, Deserialize)]
    struct LaterLine {
        number: u32,
        from: Point,
        to: Point,
        width: f64,
        lamp: String,
    }
    let line = LaterLine {
        number: 1,
        from: at(10.0, 10.0),
        to: at(50.0, 10.0),
        width: 5.0,
        lamp: "mercury".into(),
    };
    let later = Later {
        lines: vec![line],
        ..Later::default()
    };
    let mut session = session();
    session.set_part(KEY, "", &later).unwrap();
    let before = session.project().clone();
    assert!(Marks::of(&session).is_err());
    assert!(Marks::delete(&mut session, Item::Line(1)).is_err());
    assert_eq!(session.project(), &before);
}

#[test]
fn without_a_scale_distances_are_in_pixels() {
    let mut session = session();
    Marks::add_line(&mut session, at(100.0, 240.0), at(500.0, 240.0)).unwrap();
    let wave = |x: f64, _| 120.0 + 80.0 * (x / 8.0).sin();
    let seen = look(&session, &picture(&session, wave));
    assert!(session.project().calibration.scale.is_none());
    assert_eq!(seen.unit, "px");
    assert!(table::copy_line(&seen).starts_with("Distance / px\tBrightness\tRed"));
    assert_eq!(
        encoding(&session),
        tracker_core::light::Encoding::usual(640, 480)
    );
    assert_eq!(colour_name(marks(&session).colour), "All colours");
}

/// Two regions being read, in a tool that nobody has to look at.
fn reading() -> (Session, Readings) {
    let mut session = session();
    for x in [10.0, 200.0] {
        let (a, b) = (at(x, 10.0), at(x + 50.0, 60.0));
        Marks::add_region(&mut session, Shape::Rectangle, a, b).unwrap();
    }
    let mut readings = Readings::default();
    let regions = marks(&session).regions;
    readings.start(&mut session, &regions);
    assert!(session.is_working(KEY) && readings.progress().is_some());
    (session, readings)
}

#[test]
fn reading_goes_on_only_while_one_of_its_regions_is_there() {
    let (mut session, mut readings) = reading();
    Marks::delete(&mut session, Item::Region(1)).unwrap();
    let regions = marks(&session).regions;
    readings.give_up_unless(&mut session, &regions);
    assert!(session.is_working(KEY));
    Marks::delete(&mut session, Item::Region(2)).unwrap();
    let regions = marks(&session).regions;
    readings.give_up_unless(&mut session, &regions);
    assert!(!session.has_work() && readings.progress().is_none());
    assert!(readings.take_new() && !readings.take_new());
    // It was not another tool that stopped it.
    assert!(!readings.was_stopped(&session));
}

#[test]
fn what_was_read_before_another_tool_took_the_clip_is_kept() {
    let (mut session, mut readings) = reading();
    let region = marks(&session).regions[0];
    readings.pretend_to_read(3);
    assert_eq!(readings.in_frame(&region, 3), None);
    session.start_work(crate::model::Work::new("film", |_, _| Ok(())));
    assert!(readings.was_stopped(&session) && readings.take_new());
    assert!(readings.in_frame(&region, 3).is_some());
    assert!(session.is_working("film"));
    assert!(!readings.was_stopped(&session));
}
