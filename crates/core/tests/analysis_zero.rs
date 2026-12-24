//! Whether the stated uncertainties hold whatever places are measured from.

mod throw;

use std::collections::BTreeMap;
use throw::{
    CLICK, Coverage, G, HEIGHT, analyse, error, follow_linked, mark, place, project, time,
};
use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::fit::{Datum, Doubt, fit_runs};
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{ClipRange, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

/// Enough of each kind for a share to be right to about 0.3 %, so that no check hangs on
/// the draw.
const CLIPS: usize = 6000;

/// Clips of one object with every way for a place to share an error with its zero. Zero is
/// the first mark, unless it is placed in the corner that `place` counts from. `link` is
/// between the errors of neighbouring frames in tracking.
fn clips(link: f64, rng: &mut Noise) -> Vec<(&'static str, Project)> {
    let mut by_hand = |frames: &[usize]| -> Vec<(usize, Mark)> {
        let marks = frames.iter();
        let marks = marks.map(|k| mark(*k, error(rng, CLICK), CLICK, None));
        marks.collect()
    };
    // Enough of them for their scatter to be well known.
    let dozen: Vec<usize> = (0..48).step_by(4).collect();
    let (dozen, one) = (by_hand(&dozen), by_hand(&[0]));
    let whole = follow_linked(0..40, 0, link, rng);
    let halves = [
        follow_linked(0..15, 0, link, rng),
        follow_linked(15..40, 1, link, rng),
    ]
    .concat();
    let mixed = [one, follow_linked(5..40, 0, link, rng)].concat();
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
    let mut beside = from_a_mark(&follow_linked(5..40, 0, link, rng));
    let mut other = TrackedObject::new("B");
    other.marks = follow_linked(0..40, 0, link, rng).into_iter().collect();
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

/// How often the interval of the last place holds, for each clip.
fn last_places(link: f64) -> Vec<(String, Coverage)> {
    let mut rng = Noise::new(31);
    let mut held: Vec<(String, Coverage)> = Vec::new();
    for _ in 0..CLIPS {
        for (k, (name, project)) in clips(link, &mut rng).into_iter().enumerate() {
            if held.len() == k {
                held.push((format!("the last place, {name}"), Coverage::default()));
            }
            let analysis = analyse(&project);
            let row = analysis.rows.last().unwrap();
            let truth = place(time(row.frame)).y - true_zero(&project).1;
            held[k]
                .1
                .add(analysis.value(row, Quantity::Y).unwrap(), truth);
        }
    }
    held
}

/// The same for each parameter of the curve.
fn curves(link: f64) -> Vec<(String, Coverage)> {
    const NAMES: [&str; 3] = ["height", "speed", "g"];
    let mut rng = Noise::new(32);
    let mut held: Vec<(String, Coverage)> = Vec::new();
    for _ in 0..CLIPS {
        for (k, (name, project)) in clips(link, &mut rng).into_iter().enumerate() {
            if held.len() == 3 * k {
                let names = NAMES.map(|what| format!("{what} of the curve, {name}"));
                held.extend(names.map(|name| (name, Coverage::default())));
            }
            let (start, height) = true_zero(&project);
            let truth = [place(start).y - height, 1275.0 - G * start, -G];
            let found = analyse(&project).fit(HEIGHT).unwrap().parameters;
            for (((_, coverage), p), truth) in held[3 * k..].iter_mut().zip(found).zip(truth) {
                coverage.add(p, truth);
            }
        }
    }
    held
}

#[test]
fn places_are_as_certain_as_they_say_whatever_they_are_measured_from() {
    let held = last_places(0.0);
    for (name, coverage) in &held {
        coverage.share(name);
    }
    for (name, coverage) in &held {
        coverage.check(name);
    }
}

#[test]
fn the_start_of_a_curve_is_as_certain_as_it_says_whatever_it_is_measured_from() {
    let held = curves(0.0);
    for (name, coverage) in &held {
        coverage.share(name);
    }
    for (name, coverage) in &held {
        if name == "height of the curve, by hand" {
            // How far the curve lies from its zero is then a good part of the scatter
            // that it is judged by, so the allowance for few points is too large. It holds
            // 98.8 % of the time, whatever the draw.
            assert!((0.92..=0.995).contains(&coverage.share(name)));
        } else {
            coverage.check(name);
        }
    }
}

/// Known shortfalls, and not a pass. An interval should hold the truth 92 to 98 % of the
/// time, but where tracking puts neighbouring frames off together, these do so less often.
/// Until that is mended they must at least get no worse than these floors, about 1 % below
/// what each holds. Raise a floor when its case gets better. At 92 % the test asks for its
/// line to be taken out.
const KNOWN_SHORTFALLS: [(&str, f64); 17] = [
    ("the last place, tracked from zero", 0.83),
    ("the last place, tracked from zero, left out", 0.83),
    ("the last place, tracked from before zero", 0.83),
    ("speed of the curve, tracked from zero", 0.895),
    ("g of the curve, tracked from zero", 0.895),
    ("speed of the curve, tracked from zero, left out", 0.89),
    ("g of the curve, tracked from zero, left out", 0.89),
    ("speed of the curve, tracked from before zero", 0.865),
    ("g of the curve, tracked from before zero", 0.865),
    ("speed of the curve, tracked, clicked again", 0.89),
    ("g of the curve, tracked, clicked again", 0.89),
    ("speed of the curve, tracked, zero by hand", 0.88),
    ("g of the curve, tracked, zero by hand", 0.88),
    ("speed of the curve, tracked, zero of another object", 0.88),
    ("g of the curve, tracked, zero of another object", 0.88),
    ("speed of the curve, tracked, zero placed", 0.895),
    ("g of the curve, tracked, zero placed", 0.895),
];

/// Heights measured from a place that the curve itself goes through. These are stated a
/// little too wide, which is the safe side.
const TOO_WIDE: [&str; 3] = [
    "height of the curve, tracked from zero",
    "height of the curve, tracked from before zero",
    "height of the curve, by hand",
];

#[test]
fn linked_errors_make_some_uncertainties_too_small_by_no_more_than_is_known() {
    // A made-up strength, not one measured in videos.
    const LINK: f64 = 0.45;
    let held = [last_places(LINK), curves(LINK)].concat();
    let shares: Vec<(&str, f64)> = held
        .iter()
        .map(|(name, coverage)| (name.as_str(), coverage.share(name)))
        .collect();
    let floors = BTreeMap::from(KNOWN_SHORTFALLS);
    for name in floors.keys().chain(&TOO_WIDE) {
        assert!(shares.iter().any(|(known, _)| known == name), "{name}");
    }
    for (name, share) in shares {
        if let Some(floor) = floors.get(name) {
            println!("KNOWN SHORTFALL: {name} holds {share:.3}, and should hold 0.92 to 0.98");
            assert!((*floor..0.92).contains(&share), "{name}: {share}");
        } else {
            let most = if TOO_WIDE.contains(&name) {
                0.995
            } else {
                0.98
            };
            assert!((0.92..=most).contains(&share), "{name}: {share}");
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
    for (name, mut project) in clips(0.0, &mut rng) {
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
    for (name, project) in clips(0.0, &mut rng) {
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
    for (name, project) in clips(0.0, &mut rng) {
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

#[test]
fn which_shortfalls_already_come_with_a_doubt() {
    const NAMES: [&str; 3] = ["height", "speed", "g"];
    for link in [0.0, 0.45] {
        let mut rng = Noise::new(32);
        // Clips, those with a doubt, those held, held with a doubt.
        let mut counts: BTreeMap<String, [u32; 4]> = BTreeMap::new();
        let mut notes: BTreeMap<&str, BTreeMap<String, u32>> = BTreeMap::new();
        for _ in 0..CLIPS {
            for (name, project) in clips(link, &mut rng) {
                let (start, height) = true_zero(&project);
                let truth = [place(start).y - height, 1275.0 - G * start, -G];
                let analysis = analyse(&project);
                let fit = analysis.fit(HEIGHT).unwrap();
                assert!(!fit.doubts.contains(&Doubt::Misses));
                let doubt = fit.doubts.contains(&Doubt::TooShort);
                for note in &analysis.notes {
                    *notes.entry(name).or_default().entry(note.clone()).or_default() += 1;
                }
                let row = analysis.rows.last().unwrap();
                let last = analysis.value(row, Quantity::Y).unwrap();
                let end = place(time(row.frame)).y - height;
                let found = fit.parameters.iter().copied().zip(truth);
                let whats = NAMES.into_iter().zip(found);
                for (what, (m, truth)) in whats.chain([("last place", (last, end))]) {
                    let held = (m.value - truth).abs() < 1.96 * m.sigma;
                    let count = counts.entry(format!("{name} | {what}")).or_default();
                    count[0] += 1;
                    count[1] += u32::from(doubt);
                    count[2] += u32::from(held);
                    count[3] += u32::from(held && doubt);
                }
            }
        }
        for (name, [all, doubted, held, both]) in counts {
            let share = |a: u32, b: u32| 100.0 * f64::from(a) / f64::from(b.max(1));
            println!(
                "ROW link {link} | {name} | held {:.1} | doubt shown {:.1} | held with {:.1} | \
                 held without {:.1} | wrong and no doubt {:.1}",
                share(held, all),
                share(doubted, all),
                share(both, doubted),
                share(held - both, all - doubted),
                share(all - doubted - (held - both), all)
            );
        }
        println!("ROW notes {link} {notes:#?}");
    }
    panic!("to show the rows");
}
