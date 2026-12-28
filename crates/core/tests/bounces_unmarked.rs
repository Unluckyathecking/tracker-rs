//! A project without a marked bounce gives the numbers that it gave before there were any.

mod bounced;

use bounced::{Flight, analyse, clicked, followed, project, times};
use tracker_core::analysis::Quantity;
use tracker_core::fit::Model;
use tracker_core::project::{Axis, FitChoice, Project};
use tracker_core::stats::gradient;
use tracker_core::synth::Noise;

/// Followed and clicked, evenly timed and not, short and long, with and without a bounce.
fn projects() -> Vec<Project> {
    let mut rng = Noise::new(5);
    let drop = Flight::drop(1.2, 0.8);
    let mut smooth = drop.clone();
    smooth.hits.clear();
    let mut all = Vec::new();
    for (flight, rate, count, uneven) in [
        (&drop, 60.0, 90, 0.0),
        (&drop, 30.0, 40, 0.3),
        (&smooth, 60.0, 28, 0.0),
        (&drop, 30.0, 18, 0.0),
    ] {
        let times = times(count, rate, uneven, &mut rng);
        let half = count / 2;
        let whole = followed(flight, &times, 0..count, 0, 0.45, &mut rng);
        all.push(project(rate, whole));
        let mut two = followed(flight, &times, 0..half, 0, 0.0, &mut rng);
        two.extend(followed(flight, &times, half..count, 1, 0.85, &mut rng));
        two.extend(clicked(flight, &times, [2, 3].into_iter(), &mut rng));
        all.push(project(rate, two));
        let by_hand = clicked(flight, &times, (0..count).step_by(2), &mut rng);
        all.push(project(rate, by_hand));
    }
    all
}

/// Speeds and accelerations with their ± at some frames, the bend of a parabola, and a
/// gradient.
fn numbers(project: &Project) -> Vec<f64> {
    let analysis = analyse(project);
    let n = analysis.rows.len();
    let mut found = Vec::new();
    for row in [0, n / 3, n / 2, 2 * n / 3, n - 1].map(|k| &analysis.rows[k]) {
        for quantity in [Quantity::Y, Quantity::Vy, Quantity::Ay, Quantity::Speed] {
            let value = analysis.value(row, quantity);
            found.extend(value.map_or([0.0; 2], |m| [m.value, m.sigma]));
        }
    }
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: None,
    };
    let fit = analysis.fit(choice).unwrap();
    found.extend(fit.parameters.iter().flat_map(|p| [p.value, p.sigma]));
    let (at, places) = analysis.readings(Quantity::Y);
    let slope = gradient(&at, &places, at[n / 2], project.window).unwrap();
    found.extend([slope.reading.value, slope.reading.sigma()]);
    found
}

#[test]
fn nothing_changes_without_a_mark() {
    let expected = include_str!("data/bounces_unmarked.txt");
    let found: Vec<Vec<f64>> = projects().iter().map(numbers).collect();
    let expected: Vec<Vec<f64>> = expected
        .lines()
        .map(|line| line.split(' ').map(|n| n.parse().unwrap()).collect())
        .collect();
    assert_eq!(found.len(), expected.len());
    for (k, (found, expected)) in found.iter().zip(&expected).enumerate() {
        assert_eq!(found.len(), expected.len());
        for (i, (a, b)) in found.iter().zip(expected).enumerate() {
            // Logarithms and cosines can differ in the last digit from one system to another.
            assert!((a - b).abs() <= 1e-7 * b.abs() + 1e-10, "{k} {i}: {a} {b}");
        }
    }
}
