use super::*;
use crate::model::Way;
use crate::model::testing::{FRAMES, RATE, opened, tracked};
use tracker_core::analysis::Distance;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::project::{Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const ALL: Part = Part {
    first: 0,
    last: FRAMES - 1,
};

/// 100 pixels to the metre.
fn with(kind: Kind, way: Way, change: impl Fn(&mut Project)) -> Session {
    let mut opened = opened();
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    opened.project.calibration.scale = Some(Scale::Line { a, b, length: 2.0 });
    opened.project.calibration.unit = "m".into();
    opened.project.objects.push(TrackedObject::new("Ball"));
    change(&mut opened.project);
    let mut session = Session::new(opened);
    session.draw(kind, way);
    session
}

/// Followed from one click, at these pixels.
fn followed(kind: Kind, way: Way, at: impl Fn(f64) -> Point) -> Session {
    with(kind, way, |project| {
        let marks = (0..FRAMES).map(|frame| {
            let pixel = at(frame as f64 / RATE);
            (
                frame,
                Mark {
                    pixel,
                    ..tracked(frame, 0, 0)
                },
            )
        });
        project.objects[0].marks.extend(marks);
    })
}

/// Clicked in every frame, at these pixels.
fn clicked(kind: Kind, way: Way, at: &[Point]) -> Session {
    with(kind, way, |project| {
        let mark =
            |(frame, at): (usize, &Point)| (frame, Mark::by_hand(frame as f64 / RATE, *at, 12.0));
        let marks = at.iter().enumerate().map(mark);
        project.objects[0].marks.extend(marks);
    })
}

/// Clicks that miss a still object by about a pixel.
fn misses(seed: u64, count: usize) -> Vec<Point> {
    let mut noise = Noise::new(seed);
    let mut near = |middle: f64| middle + noise.gaussian();
    (0..count)
        .map(|_| Point::new(near(200.0), near(250.0)))
        .collect()
}

/// Thrown upwards at 5 m/s, and along at 1.5 m/s, without any error.
fn thrown(kind: Kind, way: Way) -> Session {
    followed(kind, way, |t| {
        Point::new(
            100.0 + 150.0 * t,
            300.0 - 100.0 * (5.0 * t - 0.5 * 9.81 * t * t),
        )
    })
}

/// The value, half its 95 % interval if it has one, and the unit.
fn number_in(session: &Session, part: Part, name: &str) -> (f64, Option<f64>, String) {
    let read = sum_up(session, part).unwrap();
    let start = format!("{name} = ");
    let text = read.numbers.iter().find_map(|n| n.strip_prefix(&start));
    let text = text.unwrap_or_else(|| panic!("no {name}: {read:?}"));
    let text = text.replace('−', "-");
    let (value, rest) = text.split_once(' ').unwrap();
    let (half, unit) = match rest.strip_prefix("± ") {
        Some(rest) => {
            let (half, unit) = rest.split_once(' ').unwrap();
            (Some(half.parse().unwrap()), unit)
        }
        None => (None, rest),
    };
    (value.parse().unwrap(), half, unit.to_owned())
}

fn all_text(session: &Session, part: Part) -> String {
    let read = sum_up(session, part).unwrap();
    let remarks = read.remarks.into_iter().map(|remark| remark.text);
    let all: Vec<String> = read
        .numbers
        .into_iter()
        .chain(read.about)
        .chain(remarks)
        .collect();
    all.join(" ")
}

fn says_change(session: &Session, part: Part) -> bool {
    let told = all_text(session, part);
    let says = told.contains("No spread or standard error: the values change with time");
    // Never one without the other.
    assert_eq!(told.contains("Spread = "), !says, "{told}");
    assert!(!(says && told.contains("Standard error = ")), "{told}");
    says
}

/// All of them, worked out here from the pixels.
#[test]
fn separate_clicks_give_every_number() {
    let at = misses(1, FRAMES);
    let session = clicked(Kind::Position, Way::Across, &at);
    let part = Part::between(44, 5);
    let values: Vec<f64> = at[5..=44].iter().map(|p| (p.x - at[0].x) / 100.0).collect();
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let square: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    let spread = (square / (n - 1.0)).sqrt();
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let read = sum_up(&session, part).unwrap();
    assert!(read.stretch.starts_with("40 points, from "), "{read:?}");
    for (name, truth) in [
        ("Mean", mean),
        ("Spread", spread),
        ("Smallest", least),
        ("Largest", most),
    ] {
        let (value, half, unit) = number_in(&session, part, name);
        let half = half.unwrap_or_else(|| panic!("{name} has no ±"));
        assert!(
            (value - truth).abs() < 0.06 * half + 1e-6,
            "{name}: {value} {truth}"
        );
        assert_eq!(unit, "m", "{name}");
    }
    // This one is not a 95 % interval, and says so.
    let (error, half, unit) = number_in(&session, part, "Standard error");
    let error = if unit == "mm" { error / 1000.0 } else { error };
    let truth = spread / n.sqrt();
    assert!((error / truth - 1.0).abs() < 0.05, "{error} {truth}");
    assert_eq!(half, None);
    assert!(all_text(&session, part).contains("one standard error and not a 95 % range"));
    assert!(!says_change(&session, part));
}

/// The plain sum would give one for them too, and it would be far too small.
#[test]
fn followed_places_have_no_standard_error() {
    let mut noise = Noise::new(4);
    let errors: Vec<f64> = (0..FRAMES).map(|_| 0.02 * noise.gaussian()).collect();
    let near = |t: f64| Point::new(200.0 + errors[(t * RATE).round() as usize], 250.0);
    for kind in [Kind::Position, Kind::Velocity, Kind::Acceleration] {
        let session = followed(kind, Way::Across, near);
        assert!(!says_change(&session, ALL), "{kind:?}");
        let told = all_text(&session, ALL);
        assert!(
            told.contains("No standard error: neighbouring points"),
            "{told}"
        );
        assert!(told.contains("Use the ± of the mean."), "{told}");
        assert!(!told.contains("Standard error = "), "{told}");
        assert!(number_in(&session, ALL, "Mean").1.is_some());
    }
}

/// Speeds share clicks with their neighbours, even where the clicks are separate.
#[test]
fn speeds_of_separate_clicks_have_no_standard_error() {
    for way in Kind::Velocity.ways() {
        let session = clicked(Kind::Velocity, *way, &misses(2, FRAMES));
        let told = all_text(&session, ALL);
        assert!(told.contains("No standard error: "), "{way:?}: {told}");
    }
}

#[test]
fn a_change_is_not_called_a_spread() {
    for (kind, way) in [
        (Kind::Position, Way::Up),
        (Kind::Position, Way::Across),
        (Kind::Velocity, Way::Up),
        (Kind::Velocity, Way::Overall),
    ] {
        let session = thrown(kind, way);
        assert!(says_change(&session, ALL), "{kind:?} {way:?}");
        assert!(number_in(&session, ALL, "Mean").1.is_some());
        let (least, most) = ("Smallest", "Largest");
        let [least, most] = [least, most].map(|name| number_in(&session, ALL, name).0);
        assert!(least < most, "{least} {most}");
    }
    // These are steady.
    assert!(!says_change(&thrown(Kind::Velocity, Way::Across), ALL));
    assert!(!says_change(&thrown(Kind::Acceleration, Way::Up), ALL));
    assert!(!says_change(&thrown(Kind::Acceleration, Way::Overall), ALL));
}

/// It ends where it began, so no straight line shows it.
#[test]
fn a_swing_is_a_change_too() {
    let swing = |t: f64| Point::new(200.0 + 50.0 * (4.0 * std::f64::consts::PI * t).sin(), 250.0);
    for kind in Kind::ALL {
        assert!(
            says_change(&followed(kind, Way::Across, swing), ALL),
            "{kind:?}"
        );
    }
}

/// Each step is far smaller than the error of a click.
#[test]
fn a_slow_drift_is_found_among_the_errors() {
    let mut at = misses(6, FRAMES);
    assert!(!says_change(
        &clicked(Kind::Position, Way::Across, &at),
        ALL
    ));
    for (frame, at) in at.iter_mut().enumerate() {
        at.x += 0.06 * frame as f64;
    }
    assert!(says_change(&clicked(Kind::Position, Way::Across, &at), ALL));
}

/// Clicks on something that lies still, as a person makes them, in a whole project.
#[test]
fn a_still_object_is_hardly_ever_said_to_change() {
    let tries = 60u64;
    for kind in [Kind::Position, Kind::Velocity] {
        for count in [8, 40] {
            let part = Part::between(0, count - 1);
            let says = |seed| {
                let session = clicked(kind, Way::Across, &misses(100 + seed, count));
                says_change(&session, part)
            };
            let wrong = (0..tries).filter(|seed| says(*seed)).count();
            assert!(wrong <= 3, "{kind:?} {count}: {wrong} of {tries}");
        }
    }
}

#[test]
fn numbers_are_in_the_unit_of_the_graph() {
    for (kind, of) in [
        (Kind::Position, ""),
        (Kind::Velocity, " s⁻¹"),
        (Kind::Acceleration, " s⁻²"),
    ] {
        let session = thrown(kind, Way::Up);
        assert_eq!(number_in(&session, ALL, "Largest").2, format!("m{of}"));
        let pixels = with(kind, Way::Up, |project| {
            project.calibration.scale = None;
            let marks = (0..FRAMES).map(|frame| (frame, tracked(frame, 0, 0)));
            project.objects[0].marks.extend(marks);
        });
        assert_eq!(number_in(&pixels, ALL, "Largest").2, format!("px{of}"));
        let told = "No scale is set, so lengths are in pixels.";
        assert!(all_text(&pixels, ALL).contains(told));
    }
}

#[test]
fn points_left_out_count_for_nothing() {
    let mut at = misses(8, FRAMES);
    at[20].x += 300.0;
    let session = with(Kind::Position, Way::Across, |project| {
        let object = &mut project.objects[0];
        for (frame, at) in at.iter().enumerate() {
            let mark = Mark::by_hand(frame as f64 / RATE, *at, 12.0);
            object.marks.insert(frame, mark);
        }
        object.left_out.insert(20);
    });
    let read = sum_up(&session, ALL).unwrap();
    assert!(read.stretch.starts_with("59 points"), "{}", read.stretch);
    assert!(number_in(&session, ALL, "Largest").0 < 0.1);
}

#[test]
fn too_few_points_are_told() {
    let few = Err("Choose a part with at least 2 points.".to_owned());
    let session = clicked(Kind::Position, Way::Across, &misses(9, FRAMES));
    for (a, b) in [(5, 5), (200, 300)] {
        assert_eq!(sum_up(&session, Part::between(a, b)), few);
    }
    let some = all_text(&session, Part::between(5, 9));
    assert!(
        some.contains("With only 5 points, the spread is rough."),
        "{some}"
    );
    assert!(!all_text(&session, ALL).contains("With only"));
}

#[test]
fn unchecked_places_and_a_wrong_distance_are_told() {
    let mut session = with(Kind::Velocity, Way::Overall, |project| {
        let object = &mut project.objects[0];
        let marks = (0..FRAMES).map(|frame| (frame, tracked(frame, 0, 0)));
        object.marks.extend(marks);
        object.to_check.extend([30, 31]);
    });
    let told = |session: &Session, part| all_text(session, part);
    let some = "This part uses 2 unchecked places.";
    assert!(told(&session, Part::between(20, 50)).contains(some));
    assert!(!told(&session, Part::between(5, 20)).contains("unchecked place"));
    // The speed at the end of this one comes from places after it.
    assert!(told(&session, Part::between(5, 29)).contains("unchecked place"));
    let (line, motion) = (2.5, 2.0);
    session
        .set_distance(Distance::Other { line, motion })
        .unwrap();
    let doubt = session.project().distance_doubt().unwrap();
    assert_eq!(told(&session, ALL).matches(&doubt).count(), 1);
}

#[test]
fn the_ends_of_a_part_stay_on_points_and_in_order() {
    let graph = thrown(Kind::Position, Way::Up).graph();
    assert_eq!(Part::whole(&graph), Some(ALL));
    let beyond = Part::between(50, 500).on(&graph);
    assert_eq!(beyond, Some(Part::between(50, 59)));
    assert_eq!(Part::between(400, 500).on(&graph), None);
    let part = Part::between(10, 20);
    assert_eq!(part.moved(End::First, 40), Part::between(20, 20));
    assert_eq!(part.moved(End::Second, 5), Part::between(10, 10));
}
