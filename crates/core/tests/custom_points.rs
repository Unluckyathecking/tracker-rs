//! Typed curves through the points of a graph: their numbers, units and uncertainties.

mod throw;

use std::cell::Cell;
use throw::{
    CLICK, Coverage, G, HEIGHT, analyse, error, follow_linked, mark, place, project, time,
};
use tracker_core::analysis::{Analysis, Quantity, unit_of};
use tracker_core::calibration::Scale;
use tracker_core::custom::{Curve, CustomError, PointsFit, fit_points};
use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{Axis, FitChoice, Mark, Project};
use tracker_core::synth::Noise;

const CLIPS: usize = 300;

fn curve(text: &str) -> Curve {
    Curve::parse(text, "t").unwrap()
}

/// Nothing held, and nothing said of where to start.
fn fitted(analysis: &Analysis, of: Quantity, text: &str) -> Result<PointsFit, CustomError> {
    fit_points(&curve(text), &analysis.points(of, None), &[], &[], &|| true)
}

/// Clicks on something that moves up and down like this, in a picture 100 pixels to the
/// unit.
fn moving(count: usize, scatter: f64, rng: &mut Noise, height: impl Fn(f64) -> f64) -> Analysis {
    let marks = (0..count).map(|frame| {
        let off = error(rng, 100.0 * scatter);
        let pixel = Point::new(100.0, 480.0 - 100.0 * height(time(frame))) + off;
        (frame, Mark::by_hand(time(frame), pixel, 14.0))
    });
    let mut project = project(marks.collect::<Vec<_>>());
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(400.0, 0.0),
        length: 4.0,
    });
    analyse(&project)
}

fn two_runs_and_clicks(rng: &mut Noise) -> Project {
    let first = follow_linked(0..20, 0, 0.45, rng);
    let second = follow_linked(20..40, 1, 0.45, rng);
    let lone = follow_linked(50..51, 2, 0.45, rng);
    let clicks = (40..44).map(|frame| mark(frame, error(rng, CLICK), CLICK, None));
    let marks = first.into_iter().chain(second).chain(clicks).chain(lone);
    let mut project = project(marks.collect::<Vec<_>>());
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(400.0, 0.0),
        length: 400.0,
    });
    project
}

/// Whoever types the formula of a ready-made curve gets the same answer, with the same ±.
#[test]
fn a_typed_curve_is_as_uncertain_as_the_ready_made_one() {
    let mut rng = Noise::new(9_100);
    for is_from_first in [false, true] {
        for between in [None, Some((time(5), time(41)))] {
            let mut project = two_runs_and_clicks(&mut rng);
            if is_from_first {
                project.calibration.origin = None;
            }
            let analysis = analyse(&project);
            for (model, text) in [
                (Model::Parabola, "y0 + v*t + a*t^2/2"),
                (Model::Line, "y0 + v*t"),
            ] {
                let choice = FitChoice {
                    axis: Axis::Y,
                    model,
                    between,
                };
                let theirs = analysis.fit(choice).unwrap();
                let points = analysis.points(Quantity::Y, between);
                let ours = fit_points(&curve(text), &points, &[], &[], &|| true).unwrap();
                for (a, b) in ours.parameters.iter().zip(&theirs.parameters) {
                    assert!((a.value - b.value).abs() < 1e-3 * b.sigma, "{a:?} {b:?}");
                    // The scale moves them all together here, and one by one there.
                    let ratio = a.sigma / b.sigma;
                    assert!((ratio - 1.0).abs() < 0.02, "{text} {ratio} {between:?}");
                }
                assert!((ours.rms / theirs.rms - 1.0).abs() < 1e-6);
                let doubts = theirs.doubts.iter().filter(|d| !d.is_about_object());
                assert_eq!(ours.doubts, doubts.copied().collect::<Vec<_>>());
                assert_eq!(ours.offsets.len(), theirs.offsets.len());
                for (a, b) in ours.offsets.iter().zip(&theirs.offsets) {
                    let (Some(a), Some(b)) = (a, b) else {
                        assert_eq!(a, b);
                        continue;
                    };
                    assert!((a.value - b.value).abs() < 1e-3 * b.sigma, "{a:?} {b:?}");
                    let ratio = a.sigma / b.sigma;
                    assert!((0.4..2.5).contains(&ratio), "{ratio}");
                }
            }
        }
    }
}

/// Speeds share points with their neighbours, and those were followed too. How much they
/// share is not worked out, so these are on the wide side: up to 17 times for the mean of 60
/// speeds, if the errors of the places are really separate. A curve through the places
/// themselves is better.
///
/// They are too small only where the speeds were smoothed over most of the points: 89 to 91 %
/// held for 40 clicks and a window of 31.
#[test]
fn uncertainties_from_speeds_and_accelerations_hold() {
    for (window, counts, least) in [
        (3, &[25][..], 0.92),
        (7, &[12, 25, 60], 0.92),
        (31, &[60], 0.92),
        (31, &[40], 0.87),
    ] {
        speeds_hold(window, counts, least);
    }
}

fn speeds_hold(window: usize, counts: &[usize], least: f64) {
    let mut worst: f64 = 1.0;
    for &count in counts {
        for link in [None, Some(0.0), Some(0.45), Some(0.85)] {
            let mut rng = Noise::new(9_200 + count as u64);
            let mut held: [Coverage; 4] = Default::default();
            for _ in 0..CLIPS {
                let marks: Vec<(usize, Mark)> = match link {
                    Some(link) => follow_linked(0..count, 0, link, &mut rng),
                    None => (0..count)
                        .map(|frame| mark(frame, error(&mut rng, CLICK), CLICK, None))
                        .collect(),
                };
                let mut project = project(marks);
                project.window = window;
                let analysis = analyse(&project);
                let speeds = fitted(&analysis, Quantity::Vy, "u - g*t").unwrap();
                held[0].add(speeds.parameters[0], 1275.0);
                held[1].add(speeds.parameters[1], G);
                let steady = fitted(&analysis, Quantity::Vx, "u + 0*t").unwrap();
                held[2].add(steady.parameters[0], 416.0);
                let steady = fitted(&analysis, Quantity::Ay, "0*t - g").unwrap();
                held[3].add(steady.parameters[0], G);
            }
            let names = ["start speed", "g from speeds", "steady speed", "g from Ay"];
            for (name, held) in names.iter().zip(&held) {
                let name = format!("{name}, {count} points, {link:?}, window {window}");
                worst = worst.min(held.share(&name));
                let wide = held.width(&name);
                assert!(wide < 18.0, "{name}: {wide}");
            }
        }
    }
    assert!(worst >= least, "{worst}, window {window}");
}

/// The scale and the zero are not in the scatter of the points.
#[test]
fn what_moves_all_points_counts() {
    let mut rng = Noise::new(9_300);
    let mut held: [Coverage; 3] = Default::default();
    for _ in 0..CLIPS {
        let mut project = project(follow_linked(0..40, 0, 0.45, &mut rng));
        // A scale that is 1 % out, and a zero put by hand elsewhere.
        let ends = error(&mut rng, CLICK * 2f64.sqrt());
        project.calibration.scale = Some(Scale::Line {
            a: Point::new(0.0, 0.0),
            b: Point::new(80.0 + ends.x, 0.0),
            length: 80.0,
        });
        let analysis = analyse(&project);
        let found = fitted(&analysis, Quantity::Y, "h + u*t - g*t^2/2").unwrap();
        for (held, (found, truth)) in held
            .iter_mut()
            .zip(found.parameters.iter().zip([80.0, 1275.0, G]))
        {
            held.add(*found, truth);
        }
    }
    for (name, held) in ["height", "speed", "g"].iter().zip(&held) {
        let share = held.share(&format!("{name}, scale 1 % out"));
        assert!(share >= 0.92, "{name}: {share}");
    }
}

#[test]
fn a_number_that_is_held_is_not_looked_for() {
    let analysis = analyse(&project(follow_linked(0..40, 0, 0.45, &mut Noise::new(3))));
    let points = analysis.points(Quantity::Y, None);
    let text = curve("y0 + v*t - g*t^2/2");
    let all = fit_points(&text, &points, &[], &[], &|| true).unwrap();
    let held = [None, None, Some(G)];
    let some = fit_points(&text, &points, &held, &[], &|| true).unwrap();
    assert_eq!(some.parameters[2], Measured::new(G, 0.0));
    // What is known already makes the others surer.
    assert!(some.parameters[1].sigma < 0.7 * all.parameters[1].sigma);
    assert!((some.parameters[1].value - 1275.0).abs() < 3.0 * some.parameters[1].sigma);
    // Held where they came out anyway, the curve stays where it is.
    let same = [Some(all.parameters[0].value), None, None];
    let same = fit_points(&text, &points, &same, &[], &|| true).unwrap();
    assert!((same.parameters[2].value / all.parameters[2].value - 1.0).abs() < 1e-6);

    let refused = |held: &[Option<f64>]| fit_points(&text, &points, held, &[], &|| true);
    let every = [Some(1.0); 3];
    assert_eq!(refused(&every).unwrap_err(), CustomError::AllHeld);
    for bad in [f64::NAN, f64::INFINITY] {
        let error = refused(&[None, Some(bad), None]).unwrap_err();
        assert_eq!(error, CustomError::HeldAtNothing("v".into()));
    }
    // A wrong one can't be made up for, and that shows.
    let wrong = refused(&[None, None, Some(0.0)]).unwrap();
    assert!(wrong.doubts.contains(&Doubt::Misses));
}

/// The value that is held takes the name's place wherever that stands.
#[test]
fn holding_leaves_the_same_curve() {
    let whole = curve("a*exp(-b*t) + c*a - b^2");
    let rest = whole.holding(&[None, Some(0.7), None]).unwrap();
    assert_eq!(rest.parameters, ["a", "c"]);
    for t in [0.0, 0.4, 2.0] {
        assert_eq!(rest.at(&[1.5, -2.0], t), whole.at(&[1.5, 0.7, -2.0], t));
    }
}

/// Nobody has to say where to start for what is usual in a lesson.
#[test]
fn usual_curves_need_no_starting_values() {
    let mut rng = Noise::new(9_400);
    let examples: [(&str, &[f64]); 12] = [
        ("A*exp(-k*t) + c", &[1.5, 3.0, 0.4]),
        ("c - A*exp(-t/T)", &[2.0, 1.5, 0.3]),
        ("A*sin(w*t + p) + c", &[0.8, 9.0, 1.1, 2.0]),
        ("A*sin(w*t + p) + c", &[0.8, 41.0, 4.0, 2.0]),
        ("A*sin(2*pi*t/T + p) + c", &[0.8, 0.31, 0.5, 2.0]),
        ("c + A*exp(-k*t)*cos(w*t + p)", &[2.0, 1.0, 1.2, 14.0, 0.6]),
        ("h - v*t - k*t^3", &[3.0, 0.5, 0.2]),
        ("h - g*(t - s)^2/2", &[3.0, 9.81, 0.5]),
        ("h - (v^2/g)*ln(cosh(g*t/v))", &[3.0, 1.6, 9.81]),
        ("A*t^n + c", &[1.2, 1.5, 0.5]),
        ("a/(1 + b*t) + c", &[2.0, 4.0, 0.3]),
        ("if(t < s, h, h - u*(t - s))", &[0.43, 3.0, 2.0]),
    ];
    for (text, truth) in examples {
        let real = curve(text);
        let analysis = moving(70, 0.004, &mut rng, |t| real.at(truth, t));
        let clock = std::time::Instant::now();
        let found = fitted(&analysis, Quantity::Y, text);
        println!("PASSMARK {text}: {:.2} s", clock.elapsed().as_secs_f64());
        let found = found.unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(found.rms < 0.006, "{text}: {}", found.rms);
        for ((name, m), truth) in real.parameters.iter().zip(&found.parameters).zip(truth) {
            let off = (m.value - truth).abs();
            assert!(off < 4.0 * m.sigma, "{text} {name}: {m:?}, not {truth}");
        }
    }
}

/// Someone who says where to start gets the answer near there.
#[test]
fn a_starting_value_decides_between_answers() {
    let mut rng = Noise::new(9_500);
    let analysis = moving(60, 0.01, &mut rng, |t| 2.0 + (8.0 * t).sin());
    let points = analysis.points(Quantity::Y, None);
    let text = curve("c + A*sin(w*t + p)");
    let from = |w: f64| {
        let starts = [None, None, Some(w), None];
        fit_points(&text, &points, &[], &starts, &|| true).unwrap()
    };
    assert!((from(7.0).parameters[2].value - 8.0).abs() < 0.1);
    assert!((from(-7.0).parameters[2].value + 8.0).abs() < 0.1);
}

#[test]
fn units_follow_from_the_formula() {
    let units = |text: &str, powers: [f64; 2]| -> Option<Vec<String>> {
        let found = curve(text).powers(powers, &[])?;
        let unit = |powers: Option<[f64; 2]>| powers.and_then(|powers| unit_of("m", powers));
        Some(
            found
                .into_iter()
                .map(|powers| unit(powers).unwrap_or_else(|| "?".into()))
                .collect(),
        )
    };
    let (length, speed) = ([1.0, 0.0], [1.0, -1.0]);
    for (text, of, expected) in [
        ("A*exp(-k*t) + c", length, &["m", "1/s", "m"][..]),
        ("A*exp(-k*t) + c", speed, &["m/s", "1/s", "m/s"]),
        ("x0 + v*t + 0.5*a*t^2", length, &["m", "m/s", "m/s^2"]),
        ("A*sin(2*pi*t/T + p)", length, &["m", "s", ""]),
        ("sqrt(a + b*t)", length, &["m^2", "m^2/s"]),
        ("1/(a + b*t)", length, &["1/m", "1/(m s)"]),
        ("c + 0.3 + b*t", length, &["m", "m/s"]),
        ("abs(a*(t - s))", length, &["m/s", "s"]),
        ("if(t < s, h, h - u*(t - s))", length, &["s", "m", "m/s"]),
        ("v*tanh(g*t/v)", speed, &["m/s", "m/s^2"]),
        // Only the product of the two is known.
        ("a*b*t + c", length, &["?", "?", "m"]),
        // Without n, nobody knows what A is in.
        ("A*t^n + c", length, &["?", "", "m"]),
        ("A*t^0.5 + c", length, &["?", "m"]),
        // The 2 may be per second or not, so A may be a length or a speed.
        ("A*(1 + 2*t)", length, &["?"]),
        ("A*(1 + t) + c", length, &["?", "m"]),
        ("A*(1 + 2*t + 3*t^2) + c", length, &["?", "m"]),
        ("c + A/(2*t - 1)", length, &["m", "?"]),
        ("A*exp(1 + 2*t)", length, &["m"]),
        ("A*(1 + k*t)", length, &["?", "?"]),
        ("A*(0 + 2*t)", length, &["m/s"]),
        // But this can only be a time.
        ("A*sin(w*(t - 0.5)) + c", length, &["m", "1/s", "m"]),
    ] {
        assert_eq!(units(text, of).unwrap(), expected, "{text}");
    }
    // These numbers have units of their own, which nobody wrote down.
    for text in ["4.9*t^2 + c", "A*exp(-2*t)", "a*sin(t)", "a*t + b*t^2 + a"] {
        assert_eq!(units(text, length), None, "{text}");
    }
    // With n held, the rest follows.
    let held = curve("A*t^n").powers(length, &[None, Some(2.0)]).unwrap();
    assert_eq!(held[0], Some([1.0, -2.0]));
}

#[test]
fn what_cannot_be_fitted_says_why() {
    let mut rng = Noise::new(9_600);
    let analysis = moving(40, 0.01, &mut rng, |t| 2.0 + t);
    let says = |text: &str| fitted(&analysis, Quantity::Y, text).unwrap_err();
    assert!(matches!(says("a*b*t"), CustomError::Inseparable(names) if names == ["a", "b"]));
    assert!(matches!(says("a*t + 0*b"), CustomError::NoEffect(names) if names == ["b"]));
    assert!(matches!(says("a*ln(t)"), CustomError::NoValue(t) if t == 0.0));
    let few = moving(3, 0.01, &mut rng, |t| t);
    let few = fitted(&few, Quantity::Y, "a + b*t + c*t^2").unwrap_err();
    assert_eq!(few, CustomError::TooFewPoints(4));
    let none = analyse(&project([]));
    for quantity in [Quantity::Y, Quantity::Vy] {
        let none = fitted(&none, quantity, "a*t").unwrap_err();
        assert_eq!(none, CustomError::TooFewPoints(2));
    }
}

/// The wrong shape is doubted, and its numbers get no ±.
#[test]
fn a_wrong_shape_is_doubted() {
    let mut rng = Noise::new(9_700);
    let analysis = moving(60, 0.004, &mut rng, |t| (6.0 * t).sin());
    let found = fitted(&analysis, Quantity::Y, "a + b*t").unwrap();
    assert!(found.doubts.contains(&Doubt::Misses));
    assert!(found.value(found.parameters[0]).unwrap().is_not_known());
}

/// A run clicked in another place on the object lies off the curve.
#[test]
fn a_run_that_lies_off_is_told() {
    let mut rng = Noise::new(9_800);
    let mut marks = follow_linked(0..30, 0, 0.0, &mut rng);
    marks.extend((30..45).map(|frame| {
        let off = Point::new(0.0, -20.0) + error(&mut rng, 0.05);
        mark(frame, off, 0.02, Some(1))
    }));
    let analysis = analyse(&project(marks));
    let found = fitted(&analysis, Quantity::Y, "h + u*t - g*t^2/2").unwrap();
    assert!((found.offsets[1].unwrap().value - 20.0).abs() < 3.0);
    let notes = analysis.notes_on_typed(Quantity::Y, None, &found);
    assert!(
        notes
            .iter()
            .any(|note| note.contains("from frame 30 to 44"))
    );
    let (_, theirs) = analysis.fit_with_notes(HEIGHT).unwrap();
    assert_eq!(notes.len(), theirs.len());
    assert!((place(0.0).y - found.parameters[0].value).abs() < 3.0);
}

/// The hardest thing that a file can ask for ends, and sooner if nobody wants it.
#[test]
fn a_hopeless_search_ends() {
    let mut text = String::from("a*t");
    for i in 0..11 {
        text += &format!("+sin(p{i}*t + {i}*p{})", (i + 1) % 11);
    }
    let mut rng = Noise::new(9_900);
    let analysis = moving(100, 0.01, &mut rng, |t| t);
    let points = analysis.points(Quantity::Y, None);
    let clock = std::time::Instant::now();
    let _ = fit_points(&curve(&text), &points, &[], &[], &|| true);
    let whole = clock.elapsed().as_secs_f64();
    println!("PASSMARK hopeless search: {whole:.1} s");
    let (asked, wanted) = (Cell::new(0), 50);
    let is_wanted = || {
        asked.set(asked.get() + 1);
        asked.get() < wanted
    };
    let clock = std::time::Instant::now();
    let _ = fit_points(&curve(&text), &points, &[], &[], &is_wanted);
    assert!(clock.elapsed().as_secs_f64() < 0.3 * whole.max(1.0));
}
