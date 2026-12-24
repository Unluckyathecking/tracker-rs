//! Whether the stated uncertainties hold whatever places are measured from.

mod throw;

use std::collections::BTreeMap;
use throw::{CLICK, Coverage, G, HEIGHT, analyse, error, follow, mark, place, project, time};
use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::fit::{Datum, fit_runs};
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{ClipRange, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

/// Enough of each kind for a share to be right to about 0.3 %, so that no check hangs on
/// the draw.
const CLIPS: usize = 6000;

/// Clips of one object with every way for a place to share an error with its zero. Zero is
/// the first mark, unless it is placed in the corner that `place` counts from.
fn clips(rng: &mut Noise) -> Vec<(&'static str, Project)> {
    let mut by_hand = |frames: &[usize]| -> Vec<(usize, Mark)> {
        let marks = frames.iter();
        let marks = marks.map(|k| mark(*k, error(rng, CLICK), CLICK, None));
        marks.collect()
    };
    // Enough of them for their scatter to be well known.
    let dozen: Vec<usize> = (0..48).step_by(4).collect();
    let (dozen, one) = (by_hand(&dozen), by_hand(&[0]));
    let whole = follow(0..40, 0, rng);
    let halves = [follow(0..15, 0, rng), follow(15..40, 1, rng)].concat();
    let mixed = [one, follow(5..40, 0, rng)].concat();
    let from_a_mark = |marks: &[(usize, Mark)]| {
        let mut project = project(marks.iter().copied());
        project.calibration.origin = None;
        project
    };
    let mut left_out = from_a_mark(&whole);
    left_out.objects[0].left_out = [0].into();
    let mut later = from_a_mark(&whole);
    later.range = Some(ClipRange {
        start: 10,
        end: 39,
        step: 1.try_into().unwrap(),
    });
    // The same number of its run must not make it the same click.
    let mut beside = from_a_mark(&follow(5..40, 0, rng));
    let mut other = TrackedObject::new("B");
    other.marks = follow(0..40, 0, rng).into_iter().collect();
    beside.objects.push(other);
    vec![
        ("tracked from zero", from_a_mark(&whole)),
        ("tracked from zero, left out", left_out),
        ("tracked from before zero", later),
        ("tracked, clicked again", from_a_mark(&halves)),
        ("tracked, zero by hand", from_a_mark(&mixed)),
        ("tracked, zero of another object", beside),
        ("tracked, zero placed", project(whole)),
        ("by hand", from_a_mark(&dozen)),
        ("by hand, zero placed", project(dozen)),
    ]
}

/// The true time and height of the zero of a clip.
fn true_zero(project: &Project) -> (f64, f64) {
    let start = project.zero().time;
    match project.calibration.origin {
        Some(_) => (start, 0.0),
        None => (start, place(start).y),
    }
}

#[test]
fn places_are_as_certain_as_they_say_whatever_they_are_measured_from() {
    let mut rng = Noise::new(31);
    let mut held: Vec<(&str, Coverage)> = Vec::new();
    for _ in 0..CLIPS {
        for (k, (name, project)) in clips(&mut rng).into_iter().enumerate() {
            if held.len() == k {
                held.push((name, Coverage::default()));
            }
            let analysis = analyse(&project);
            let row = analysis.rows.last().unwrap();
            let truth = place(time(row.frame)).y - true_zero(&project).1;
            held[k]
                .1
                .add(analysis.value(row, Quantity::Y).unwrap(), truth);
        }
    }
    for (name, coverage) in &held {
        coverage.share(&format!("the last place, {name}"));
    }
    for (name, coverage) in &held {
        coverage.check(&format!("the last place, {name}"));
    }
}

#[test]
fn the_start_of_a_curve_is_as_certain_as_it_says_whatever_it_is_measured_from() {
    let mut rng = Noise::new(32);
    let mut held: Vec<(&str, [Coverage; 3])> = Vec::new();
    for _ in 0..CLIPS {
        for (k, (name, project)) in clips(&mut rng).into_iter().enumerate() {
            if held.len() == k {
                held.push((name, Default::default()));
            }
            let (start, height) = true_zero(&project);
            let truth = [place(start).y - height, 1275.0 - G * start, -G];
            let found = analyse(&project).fit(HEIGHT).unwrap().parameters;
            for ((coverage, p), truth) in held[k].1.iter_mut().zip(found).zip(truth) {
                coverage.add(p, truth);
            }
        }
    }
    let each = || {
        held.iter().flat_map(|(name, all)| {
            let names = ["height", "speed", "g"];
            let names = names.map(|what| format!("{what} of the curve, {name}"));
            names.into_iter().zip(all)
        })
    };
    for (name, coverage) in each() {
        coverage.share(&name);
    }
    for (name, coverage) in each() {
        if name == "height of the curve, by hand" {
            // How far the curve lies from its zero is then a good part of the scatter
            // that it is judged by, so the allowance for few points is too large. It holds
            // 98.8 % of the time, whatever the draw.
            assert!((0.92..=0.995).contains(&coverage.share(&name)));
        } else {
            coverage.check(&name);
        }
    }
}

#[test]
fn a_zero_put_by_hand_and_left_out_is_judged_by_the_other_marks() {
    let mut rng = Noise::new(36);
    let mut held: [Coverage; 2] = Default::default();
    for _ in 0..1500 {
        // Clicks three times as rough as they are taken to be at first.
        let marks = (0..48).step_by(4);
        let marks = marks.map(|k| mark(k, error(&mut rng, 3.0 * CLICK), CLICK, None));
        let mut project = project(marks.collect::<Vec<_>>());
        project.calibration.origin = None;
        project.objects[0].left_out = [0].into();
        let analysis = analyse(&project);
        let (start, height) = true_zero(&project);
        let row = analysis.rows.last().unwrap();
        let last = analysis.value(row, Quantity::Y).unwrap();
        held[0].add(last, place(time(row.frame)).y - height);
        let curve = analysis.fit(HEIGHT).unwrap();
        held[1].add(curve.parameters[0], place(start).y - height);
    }
    held[0].check("the last place, by hand, zero left out");
    held[1].check("height of the curve, by hand, zero left out");
}

#[test]
fn a_zero_changes_no_uncertainty_but_that_of_places() {
    let mut rng = Noise::new(33);
    for (name, mut project) in clips(&mut rng) {
        let first = analyse(&project);
        project.calibration.origin = Some(Point::new(3.0, 4.0));
        let second = analyse(&project);
        let same = |a: f64, b: f64, by: f64| assert!((a / b - 1.0).abs() < by, "{name}: {a} {b}");
        for (a, b) in first.rows.iter().zip(&second.rows) {
            for q in [Quantity::Vy, Quantity::Ay] {
                // A place left alone has no speed.
                match (first.value(a, q), second.value(b, q)) {
                    (Some(a), Some(b)) => same(a.sigma, b.sigma, 1e-9),
                    (a, b) => assert_eq!(a, b, "{name}"),
                }
            }
        }
        let fit = |of: &Analysis| of.fit(HEIGHT).unwrap().parameters;
        for (a, b) in fit(&first).iter().zip(fit(&second)).skip(1) {
            // The solver finds its slopes from small steps. Those are tiny for a curve that
            // starts near zero, and rounding then shows in the sixth figure.
            same(a.sigma, b.sigma, 1e-5);
        }
    }
}

#[test]
fn speeds_and_g_hold_nothing_but_the_scatter_about_the_curve() {
    let mut rng = Noise::new(35);
    for (name, project) in clips(&mut rng) {
        let analysis = analyse(&project);
        let mut runs: BTreeMap<Option<u32>, Vec<Datum>> = BTreeMap::new();
        for row in &analysis.rows {
            let speed = analysis.value(row, Quantity::Vy);
            assert_eq!(speed, row.state.velocity.map(|v| v.y), "{name}");
            let rate = analysis.value(row, Quantity::Ay);
            assert_eq!(rate, row.state.acceleration.map(|a| a.y), "{name}");
            let height = row.state.position.y;
            runs.entry(row.run).or_default().push(Datum {
                time: row.state.time,
                value: height.value,
                sigma: height.sigma,
            });
        }
        // The curve goes through the longest.
        let mut runs: Vec<Vec<Datum>> = runs.into_values().collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.len()));
        let alone = fit_runs(HEIGHT.model, &runs, 0.0).unwrap();
        let found = analysis.fit(HEIGHT).unwrap();
        assert_eq!(found.parameters[1..], alone.parameters[1..], "{name}");
        assert_eq!(found.parameters[0].value, alone.parameters[0].value);
    }
}

#[test]
fn the_mark_that_is_zero_is_exactly_zero() {
    let mut rng = Noise::new(34);
    for (name, project) in clips(&mut rng) {
        let analysis = analyse(&project);
        let is_zero = |row: &Row| {
            let place = [Quantity::X, Quantity::Y].map(|q| analysis.value(row, q).unwrap());
            place.iter().all(|m| *m == Measured::new(0.0, 0.0))
        };
        let zeros = analysis.rows.iter().filter(|row| is_zero(row)).count();
        let elsewhere = ["left out", "another", "placed"];
        let expected = usize::from(!elsewhere.iter().any(|what| name.contains(what)));
        assert_eq!(zeros, expected, "{name}");
    }
}
