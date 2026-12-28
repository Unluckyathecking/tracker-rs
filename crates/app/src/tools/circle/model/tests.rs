use super::*;
use crate::model::Step;
use crate::model::testing::{opened, session};
use std::f64::consts::PI;
use tracker_core::calibration::Scale;
use tracker_core::project::{Bounce, Mark, TrackedObject};
use tracker_core::synth::Noise;

const CENTRE: Point = Point::new(320.0, 240.0);

fn round(centre: Point, radius: f64, count: usize, turn: f64) -> Vec<Point> {
    (0..count)
        .map(|k| centre + Point::new(radius, 0.0).rotated(turn * k as f64 / count as f64))
        .collect()
}

fn click(session: &mut Session, places: &[Point]) {
    for at in places {
        Points::add(session, *at).unwrap();
    }
}

fn found(session: &Session) -> Result<Found, String> {
    look(session, &Points::of(session).unwrap())
}

/// 100 pixels to the metre.
fn draw_line(session: &mut Session) {
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2".into();
    session.set_length();
}

/// An object that goes round, 5 degrees in each frame, marked by hand.
fn swung(radius: f64, frames: usize) -> Session {
    let mut opened = opened();
    let mut object = TrackedObject::new("Ball");
    for frame in 0..frames {
        let turn = (5.0 * frame as f64).to_radians();
        let at = CENTRE + Point::new(radius, 0.0).rotated(turn);
        let mark = Mark::by_hand(opened.clip.time(frame), at, 8.0);
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    Session::new(opened)
}

fn use_path(session: &mut Session, part: Option<[usize; 2]>) {
    let points = Points {
        through: Through::Object(session.chosen_object().number),
        part,
        ..Points::of(session).unwrap()
    };
    points.save(session, "points of the circle").unwrap();
}

/// How a camera that looks up at a wall sees a place on it, in metres from its corner.
fn tilted(p: Point) -> Point {
    let far = 1.0 + 0.12 * p.y + 0.03 * p.x;
    Point::new(60.0 + 130.0 * p.x / far, 450.0 - 120.0 * p.y / far)
}

const WALL: (f64, f64) = (4.0, 3.0);

fn straighten(session: &mut Session, sides: (f64, f64)) {
    let (w, h) = WALL;
    let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    let corners = corners.map(|(x, y)| tilted(Point::new(x, y)));
    session.set_rectangle(corners, sides, Unit::Metres).unwrap();
}

/// As a wide lens shows the top of a wall.
fn unbend(session: &mut Session) {
    let edge = [
        (60.0, 60.0),
        (190.0, 48.0),
        (320.0, 44.0),
        (450.0, 48.0),
        (580.0, 60.0),
    ];
    let edge = edge.map(|(x, y)| Point::new(x, y));
    session.set_edge(&edge).unwrap();
}

#[test]
fn clicks_give_the_radius_and_the_centre_in_the_unit_of_the_scale() {
    let mut s = session();
    click(&mut s, &round(CENTRE, 150.0, 6, TAU));
    let pixels = found(&s).unwrap();
    assert!((pixels.circle.radius.value - 150.0).abs() < 1e-6);
    assert!(pixels.radius("px").ends_with(" px") && pixels.radius("px").contains(" ± "));
    assert!(about_uncertainty(&s).starts_with("No scale is set"));
    assert!(counts_from(&s).contains("corner"));
    draw_line(&mut s);
    let circle = found(&s).unwrap().circle;
    assert!((circle.radius.value - 1.5).abs() < 1e-9 && circle.radius.scale > 0.0);
    // From the bottom left corner of the picture, which is 480 high.
    assert!(circle.centre.distance(Point::new(3.2, 2.4)) < 1e-9);
}

#[test]
fn the_path_of_an_object_or_a_part_of_it_is_used() {
    let mut s = swung(150.0, 40);
    use_path(&mut s, None);
    let whole = found(&s).unwrap();
    assert!((whole.circle.radius.value - 150.0).abs() < 1e-6);
    assert!((whole.circle.reach.to_degrees() - 195.0).abs() < 1e-6);
    assert!(whole.stretch.unwrap().starts_with("40 points, from "));
    // The first point is zero, to the right of the centre.
    assert!(whole.circle.centre.distance(Point::new(-150.0, 0.0)) < 1e-6);
    use_path(&mut s, Some([10, 29]));
    let part = found(&s).unwrap();
    assert_eq!(part.through.len(), 20);
    assert!(part.circle.radius.placing > whole.circle.radius.placing);
    use_path(&mut s, Some([10, 11]));
    assert!(found(&s).unwrap_err().contains("this part has fewer"));
}

#[test]
fn it_says_in_words_why_there_is_no_circle() {
    let mut s = session();
    click(&mut s, &round(CENTRE, 150.0, 6, TAU)[..2]);
    assert!(found(&s).unwrap_err().ends_with("2 so far."));
    let mut s = session();
    click(&mut s, &round(CENTRE, 200.0, 5, 0.1));
    assert!(found(&s).unwrap_err().contains("too close together"));
    let mut s = session();
    click(
        &mut s,
        &[(100.0, 100.0), (200.0, 101.0), (300.0, 100.0)].map(|(x, y)| Point::new(x, y)),
    );
    assert!(
        found(&s)
            .unwrap_err()
            .contains("too short an arc to know the radius")
    );
    // Hardly any swing.
    let mut s = swung(200.0, 3);
    use_path(&mut s, None);
    assert!(found(&s).unwrap_err().contains("too short an arc"));
}

#[test]
fn points_that_are_not_on_a_circle_give_no_uncertainty_and_change_nothing() {
    let mut s = session();
    let ellipse = round(CENTRE, 100.0, 8, TAU).into_iter();
    let ellipse = ellipse.map(|p| Point::new(320.0 + 2.0 * (p.x - 320.0), p.y));
    click(&mut s, &ellipse.collect::<Vec<_>>());
    let found = found(&s).unwrap();
    assert!(found.radius("px").starts_with("about ") && !found.radius("px").contains('±'));
    let remarks = found.remarks(&s);
    assert!(remarks[0].0.contains("not on a circle") && remarks[0].1);
    assert!(remarks[0].0.contains("“Camera correction”"));
    assert!(scale::plan(&s, &found, (1.0, Unit::Metres)).is_err());
}

#[test]
fn three_points_are_said_to_prove_nothing() {
    let mut s = session();
    click(&mut s, &round(CENTRE, 150.0, 3, TAU));
    let remarks = found(&s).unwrap().remarks(&s);
    assert!(remarks[0].0.contains("Any 3 points are on some circle"));
}

#[test]
fn the_centre_becomes_zero_in_one_step() {
    for is_tilted in [false, true] {
        let mut s = swung(100.0, 40);
        if is_tilted {
            straighten(&mut s, WALL);
        } else {
            draw_line(&mut s);
        }
        s.turn_axes(0.3);
        s.settle();
        click(&mut s, &round(CENTRE, 100.0, 8, TAU));
        let before = s.project().clone();
        let circle = found(&s).unwrap();
        assert!(about_zero(&s).contains("no longer count from the first point"));
        set_zero(&mut s, &circle).unwrap();
        let after = found(&s).unwrap();
        assert!(after.circle.centre.length() < 1e-9, "{after:?}");
        let radii = (after.circle.radius.value, circle.circle.radius.value);
        assert!((radii.0 - radii.1).abs() < 1e-9);
        assert_eq!(s.project().calibration.angle, 0.3);
        assert!(is_zero(&s, after.centre.unwrap()));
        assert!(about_zero(&s).contains("takes the place of the zero"));
        s.undo();
        assert_eq!(*s.project(), before);
    }
}

/// As with a pendulum, whose hinge is often above the picture.
#[test]
fn a_centre_outside_the_picture_can_be_zero_but_not_one_far_away() {
    let mut s = session();
    let hinge = Point::new(320.0, -200.0);
    let swing = |radius: f64| -> Vec<Point> {
        let turns = (0..8).map(|k| PI * (0.25 + 0.5 * f64::from(k) / 7.0));
        turns
            .map(|turn| hinge + Point::new(radius, 0.0).rotated(turn))
            .collect()
    };
    click(&mut s, &swing(420.0));
    let circle = found(&s).unwrap();
    assert!(circle.centre.as_ref().unwrap().distance(hinge) < 1e-6);
    set_zero(&mut s, &circle).unwrap();
    assert!(s.project().calibration.origin.unwrap().y < -199.0);
    assert!(s.place_zero(Point::new(320.0, -9000.0)).is_err());
    assert!(s.place_zero(Point::new(f64::NAN, 0.0)).is_err());
}

#[test]
fn a_typed_radius_becomes_the_scale_in_one_step() {
    for (is_bent, has_line) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut s = swung(100.0, 40);
        if has_line {
            draw_line(&mut s);
        }
        if is_bent {
            unbend(&mut s);
        }
        // They are on a circle once the lens is corrected, or nearly so.
        click(&mut s, &round(CENTRE, 60.0, 8, TAU));
        let before = s.project().clone();
        let (points, circle) = (Points::of(&s).unwrap(), found(&s).unwrap());
        let plan = scale::plan(&s, &circle, (25.0, Unit::Centimetres)).unwrap();
        let says_so = plan.note.contains("the place of your line of 2 m");
        assert_eq!(says_so, has_line, "{}", plan.note);
        set_radius(&mut s, &points, &circle, (25.0, Unit::Centimetres)).unwrap();
        let after = found(&s).unwrap().circle.radius;
        assert!((after.value - 25.0).abs() < 0.01, "{after:?}");
        assert_eq!(s.project().calibration.unit(), "cm");
        // Every length is now as unsure as the circle was, or a little more.
        let share = circle.circle.radius.placing / circle.circle.radius.value;
        assert!(
            after.scale / after.value > 0.95 * share,
            "{after:?} {share}"
        );
        assert_eq!(s.step(), Step::Graph);
        s.undo();
        assert_eq!(*s.project(), before);
        s.redo();
        assert_eq!(found(&s).unwrap().circle.radius, after);
    }
}

#[test]
fn a_tilted_camera_stays_corrected_by_a_typed_radius() {
    let mut s = swung(100.0, 40);
    // Both sides were typed 1.25 times too long.
    straighten(&mut s, (1.25 * WALL.0, 1.25 * WALL.1));
    let on_wall = round(Point::new(2.0, 1.5), 1.2, 40, TAU);
    click(&mut s, &on_wall.into_iter().map(tilted).collect::<Vec<_>>());
    let (points, circle) = (Points::of(&s).unwrap(), found(&s).unwrap());
    assert!(!circle.circle.is_off && (circle.circle.radius.value - 1.5).abs() < 1e-9);
    // It is no circle in the picture.
    let centre = circle.centre.clone().unwrap();
    let far = circle.outline.iter().flatten().map(|p| p.distance(centre));
    let (least, most) = far.fold((f64::MAX, 0.0_f64), |(a, b), d| (a.min(d), b.max(d)));
    assert!(most > 1.2 * least, "{least} {most}");
    for at in circle.outline.iter().flatten() {
        let off = circle.mapping.to_world(*at).distance(circle.circle.centre);
        assert!((off - 1.5).abs() < 1e-6);
    }
    let before = s.project().clone();
    let plan = scale::plan(&s, &circle, (120.0, Unit::Centimetres)).unwrap();
    assert!(
        plan.note
            .contains("400 cm by 300 cm, instead of 5 m by 3.75 m"),
        "{}",
        plan.note
    );
    set_radius(&mut s, &points, &circle, (120.0, Unit::Centimetres)).unwrap();
    assert!(s.project().calibration.has_rectangle());
    assert!((found(&s).unwrap().circle.radius.value - 120.0).abs() < 1e-6);
    s.undo();
    assert_eq!(*s.project(), before);
}

/// The rectangle cannot say that lengths are less sure than its own corners.
#[test]
fn a_circle_that_is_less_sure_than_the_rectangle_is_refused() {
    let mut s = session();
    straighten(&mut s, WALL);
    let small = round(Point::new(2.0, 1.5), 0.3, 3, TAU);
    click(&mut s, &small.into_iter().map(tilted).collect::<Vec<_>>());
    let plan = scale::plan(&s, &found(&s).unwrap(), (1.0, Unit::Metres));
    assert!(plan.err().unwrap().contains("surer scale than this circle"));
}

#[test]
fn a_ruler_with_marks_is_left_alone() {
    let mut opened = opened();
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    opened.project.calibration.scale = Some(Scale::Line { a, b, length: 2.0 });
    opened.project.calibration.unit = "m".into();
    opened.project.calibration.marks_between = [140.0, 180.0, 220.0, 260.0]
        .map(|y| Point::new(50.0, y))
        .to_vec();
    let mut s = Session::new(opened);
    click(&mut s, &round(CENTRE, 150.0, 8, TAU));
    let plan = scale::plan(&s, &found(&s).unwrap(), (1.0, Unit::Metres));
    assert!(plan.err().unwrap().contains("marks along a ruler"));
}

#[test]
fn nothing_changes_while_points_arrive() {
    let mut s = swung(100.0, 3);
    let (a, b) = (Point::new(10.0, 10.0), Point::new(90.0, 10.0));
    s.track(5, crate::model::testing::circle(CENTRE));
    assert!(!s.is_settled());
    let before = s.project().calibration.clone();
    let line = Scale::Line { a, b, length: 1.0 };
    assert!(s.place_zero(CENTRE).is_err() && s.set_scale(line, Unit::Metres).is_err());
    assert_eq!(s.project().calibration, before);
}

/// The true radius is typed, and then something else is measured. Its ± has to hold the
/// truth as often as it says.
#[test]
fn a_scale_from_a_radius_is_as_sure_as_it_says() {
    const RUNS: usize = 300;
    let mut rng = Noise::new(3);
    let click_error = session().project().calibration.click_error();
    // Pixels in a flat view, metres on a tilted wall.
    for (name, is_tilted, count, reach) in [
        ("round it", false, 6, TAU),
        ("half of it", false, 6, PI),
        ("many points", false, 40, TAU),
        ("a tilted wall", true, 40, TAU),
    ] {
        let (mut inside, mut given) = (0, 0);
        for _ in 0..RUNS {
            let mut shake = |p: Point| p + Point::new(rng.gaussian(), rng.gaussian()) * click_error;
            let mut opened = opened();
            let (radius, on_circle, ends) = if is_tilted {
                let (w, h) = WALL;
                let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
                let corners = corners.map(|(x, y)| shake(tilted(Point::new(x, y))));
                let (width, height) = (2.0 * w, 2.0 * h);
                opened.project.calibration.scale = Some(Scale::Rectangle {
                    corners,
                    width,
                    height,
                });
                opened.project.calibration.unit = "m".into();
                let places = round(Point::new(2.0, 1.5), 1.2, count, reach);
                let ends = [Point::new(1.0, 1.0), Point::new(3.0, 2.0)].map(tilted);
                (1.2, places.into_iter().map(tilted).collect(), ends)
            } else {
                let ends = [Point::new(100.0, 100.0), Point::new(500.0, 300.0)];
                (90.0, round(CENTRE, 90.0, count, reach), ends)
            };
            let clicks: Vec<Point> = on_circle.into_iter().map(shake).collect();
            let points = Points {
                clicks,
                ..Points::default()
            };
            opened.project.set_part(KEY, &points).unwrap();
            let mut s = Session::new(opened);
            let circle = found(&s).unwrap();
            if set_radius(&mut s, &points, &circle, (radius, Unit::Metres)).is_err() {
                continue;
            }
            given += 1;
            let ruler = Ruler::new(s.project()).unwrap();
            let ends_exact = ends.map(|at| Place::click(at, 0.0));
            let length = ruler.tape(ends_exact[0], ends_exact[1]).unwrap().length;
            let truth = match is_tilted {
                true => 5.0_f64.sqrt(),
                false => ends[0].distance(ends[1]),
            };
            inside += usize::from((length.value - truth).abs() < 1.96 * length.scale);
        }
        let share = inside as f64 / given as f64;
        println!("PASSMARK scale from a radius, {name}: {share:.3} inside, {given} of {RUNS}");
        assert!(
            given > RUNS / 2 && share > 0.92,
            "{name}: {share} of {given}"
        );
    }
}

/// The sides of the rectangle are changed, and then lengths within it are measured.
#[test]
fn a_rectangle_that_took_its_sides_from_a_circle_is_as_sure_as_it_says() {
    const RUNS: usize = 300;
    let mut rng = Noise::new(5);
    let (w, h) = (640.0, 480.0);
    let click_error = session().project().calibration.click_error();
    let flat = |p: Point| Point::new(50.0 + 100.0 * p.x, 340.0 - 100.0 * p.y);
    let on_wall = |p: Point| {
        let far = 1.0 + 0.12 * p.y + 0.06 * p.x;
        Point::new(50.0 + 130.0 * p.x / far, 400.0 - 130.0 * p.y / far)
    };
    let mut results = Vec::new();
    for (name, is_flat, sides, centre, radius) in [
        (
            "flat, far from it",
            true,
            (2.0, 1.4),
            Point::new(4.6, 1.0),
            1.0,
        ),
        (
            "tilted, far from it",
            false,
            (1.6, 1.2),
            Point::new(3.6, 1.0),
            0.9,
        ),
        (
            "flat, beside it",
            true,
            (2.0, 1.4),
            Point::new(3.0, 1.0),
            0.8,
        ),
        (
            "flat, partly in it",
            true,
            (2.0, 1.4),
            Point::new(1.8, 0.7),
            0.9,
        ),
        (
            "tilted, in it",
            false,
            (4.0, 2.2),
            Point::new(2.0, 1.1),
            1.0,
        ),
        (
            "flat, round it",
            true,
            (2.0, 1.4),
            Point::new(1.0, 0.7),
            1.3,
        ),
    ] {
        let see = |p| if is_flat { flat(p) } else { on_wall(p) };
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let corners = corners.map(|(x, y)| Point::new(x * sides.0, y * sides.1));
        let at = |x, y| Point::new(x * sides.0, y * sides.1);
        let lengths = [
            (at(0.0, 0.5), at(0.3, 0.5)),
            (at(0.4, 0.4), at(0.6, 0.6)),
            (at(0.1, 0.1), at(0.1, 0.4)),
            (at(0.9, 0.7), at(0.9, 1.0)),
        ];
        let (mut inside, mut given) = ([0; 4], 0);
        for _ in 0..RUNS {
            let mut shake = |p: Point| p + Point::new(rng.gaussian(), rng.gaussian()) * click_error;
            let mut opened = opened();
            opened.project.calibration.scale = Some(Scale::Rectangle {
                corners: corners.map(|p| shake(see(p))),
                width: 3.0 * sides.0,
                height: 3.0 * sides.1,
            });
            opened.project.calibration.unit = "m".into();
            let clicks: Vec<Point> = round(centre, radius, 40, TAU)
                .into_iter()
                .map(see)
                .collect();
            let is_seen = |p: &Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
            assert!(clicks.iter().all(is_seen), "{name}");
            let clicks = clicks.into_iter().map(shake).collect();
            let points = Points {
                clicks,
                ..Points::default()
            };
            opened.project.set_part(KEY, &points).unwrap();
            let mut s = Session::new(opened);
            let circle = found(&s).unwrap();
            if set_radius(&mut s, &points, &circle, (radius, Unit::Metres)).is_err() {
                continue;
            }
            given += 1;
            let ruler = Ruler::new(s.project()).unwrap();
            for ((a, b), inside) in lengths.iter().zip(&mut inside) {
                let ends = [a, b].map(|p| Place::click(see(*p), 0.0));
                let length = ruler.tape(ends[0], ends[1]).unwrap().length;
                let off = (length.value - a.distance(*b)).abs();
                *inside += usize::from(off < 1.96 * length.scale);
            }
        }
        println!("PASSMARK sides from a circle {name}: {given} of {RUNS}, inside {inside:?}");
        results.push((name, given, inside));
    }
    for (name, given, inside) in &results {
        let far = name.contains("far from");
        assert!(!far || *given == 0, "{name}: {given}");
        for inside in inside {
            let share = *inside as f64 / (*given).max(1) as f64;
            assert!(*given < 20 || share > 0.9, "{name}: {share} of {given}");
        }
    }
    assert!(results.iter().any(|(_, given, _)| *given > RUNS / 2));
}

/// Two objects, of which only the second goes round.
#[test]
fn the_path_of_an_object_stays_that_of_the_same_one() {
    let mut opened = opened();
    for (name, radius) in [("Ball", 60.0), ("Wheel", 150.0)] {
        let mut object = TrackedObject::new(name);
        for frame in 0..40 {
            let turn = (5.0 * frame as f64).to_radians();
            let at = CENTRE + Point::new(radius, 0.0).rotated(turn);
            let mark = Mark::by_hand(opened.clip.time(frame), at, 8.0);
            object.marks.insert(frame, mark);
        }
        opened.project.objects.push(object);
    }
    let again = || crate::model::testing::opened();
    let mut s = Session::new(opened);
    s.choose_object(1);
    use_path(&mut s, None);
    let radius = |s: &Session| found(s).unwrap().circle.radius.value;
    assert!((radius(&s) - 150.0).abs() < 1e-6);
    s.choose_object(0);
    assert!((radius(&s) - 150.0).abs() < 1e-6);
    // As when the file is opened again, which chooses the first.
    let mut reopened = again();
    reopened.project = Project::from_bytes(&s.project().to_bytes().unwrap()).unwrap();
    let mut s = Session::new(reopened);
    assert_eq!(s.chosen_object().name, "Ball");
    assert!((radius(&s) - 150.0).abs() < 1e-6);
    // The scale is checked against the same one.
    let (points, circle) = (Points::of(&s).unwrap(), found(&s).unwrap());
    set_radius(&mut s, &points, &circle, (3.0, Unit::Metres)).unwrap();
    assert!((radius(&s) - 3.0).abs() < 0.01);
    s.remove_object(1);
    assert!(found(&s).unwrap_err().contains("has been removed"));
    s.undo();
    assert!((radius(&s) - 3.0).abs() < 0.01);
}

#[test]
fn each_change_to_the_points_is_one_step_to_undo() {
    let mut s = session();
    click(&mut s, &round(CENTRE, 150.0, 4, TAU));
    let four = Points::of(&s).unwrap();
    for x in 1..5 {
        Points::move_to(&mut s, 1, Point::new(f64::from(x), 900.0)).unwrap();
    }
    s.settle();
    // Held inside the picture.
    assert_eq!(Points::of(&s).unwrap().clicks[1], Point::new(4.0, 480.0));
    Points::remove_last(&mut s).unwrap();
    assert_eq!(Points::of(&s).unwrap().clicks.len(), 3);
    s.undo();
    s.undo();
    assert_eq!(Points::of(&s).unwrap(), four);
    for _ in 0..4 {
        s.undo();
    }
    assert!(Points::of(&s).unwrap().is_empty() && s.can_undo().is_none());
}

#[test]
fn a_double_click_is_one_point_and_there_is_a_most() {
    let mut s = session();
    click(&mut s, &[CENTRE, CENTRE + Point::new(1.0, 1.0)]);
    assert_eq!(Points::of(&s).unwrap().clicks.len(), 1);
    let around = round(CENTRE, 200.0, MOST - 1, TAU);
    click(&mut s, &around);
    assert!(Points::add(&mut s, CENTRE).is_err());
    assert_eq!(Points::of(&s).unwrap().clicks.len(), MOST);
}

#[test]
fn the_ends_of_a_part_never_cross() {
    let mut points = Points::default();
    points.cut(20, true, 59);
    assert_eq!(points.part, Some([20, 59]));
    points.cut(40, false, 59);
    points.cut(50, true, 59);
    assert_eq!(points.part, Some([50, 59]));
    points.cut(30, false, 59);
    assert_eq!(points.part, Some([0, 30]));
}

#[test]
fn a_circle_from_a_file_that_makes_no_sense_is_refused_and_kept() {
    let on = CENTRE;
    let far = Point::new(1e9, 0.0);
    let part = |a, b| Points {
        part: Some([a, b]),
        ..Points::default()
    };
    let clicks = |clicks| Points {
        clicks,
        ..Points::default()
    };
    for bad in [
        clicks(vec![on, far]),
        clicks(vec![on; MOST + 1]),
        part(5, 4),
        part(0, 60),
        part(0, 1_000_000),
    ] {
        let mut opened = opened();
        opened.project.set_part(KEY, &bad).unwrap();
        let mut s = Session::new(opened);
        assert!(Points::of(&s).unwrap_err().ends_with('.'), "{bad:?}");
        assert!(Points::add(&mut s, on).is_err() && s.can_undo().is_none());
        assert_eq!(s.part::<Points>(KEY).unwrap(), bad);
    }
    let mut opened = opened();
    opened.project.set_part(KEY, &part(0, 59)).unwrap();
    assert!(Points::of(&Session::new(opened)).is_ok());
}

#[test]
fn numbers_without_an_uncertainty_have_three_figures() {
    for (value, told) in [
        (1234.5, 1230.0),
        (0.012345, 0.0123),
        (-25.17, -25.2),
        (0.0, 0.0),
    ] {
        assert!((rough(value) - told).abs() < 1e-9 * (1.0 + told.abs()));
    }
}

/// They are what somebody typed, so fewer figures would make another length of them.
#[test]
fn typed_lengths_keep_their_figures_and_a_limit_is_rounded_up() {
    use tracker_core::notation::{Figures, Notation, Style, within};
    let style = Style {
        figures: Figures::at_most(1).unwrap(),
        ..Style::default()
    };
    let units = Default::default();
    within(Notation { units, style }, || {
        let mut s = swung(100.0, 40);
        s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        s.length_text = "2.45".into();
        s.set_length();
        click(&mut s, &round(CENTRE, 60.0, 8, TAU));
        let circle = found(&s).unwrap();
        let plan = scale::plan(&s, &circle, (25.0, Unit::Centimetres)).unwrap();
        assert!(plan.note.contains("your line of 2.45 m"), "{}", plan.note);

        let least = 0.1 * circle.circle.radius.placing;
        let said = &circle.remarks(&s)[0].0;
        let (_, limit) = said.split_once("less than ").expect(said);
        let limit = limit.replace('\u{a0}', " ");
        let (number, rest) = limit.split_once(' ').unwrap();
        let metres = match &rest[..2] {
            "mm" => 0.001,
            "cm" => 0.01,
            "µm" => 1e-6,
            _ => 1.0,
        };
        let shown = number.parse::<f64>().unwrap() * metres;
        assert!(shown >= least * (1.0 - 1e-9), "{said} for {least}");
    });
}

#[test]
fn a_circle_across_a_marked_bounce_says_so() {
    let mut session = swung(100.0, 40);
    let is_told = |session: &Session| {
        let remarks = found(session).unwrap().remarks(session);
        remarks
            .iter()
            .any(|(text, _)| text.contains("bounce is marked"))
    };
    use_path(&mut session, None);
    assert!(!is_told(&session));
    session.mark_bounce(Bounce::after(25), None).unwrap();
    assert!(is_told(&session));
    use_path(&mut session, Some([0, 25]));
    assert!(!is_told(&session));
}
