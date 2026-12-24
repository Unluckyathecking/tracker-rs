//! Gradients and means of places when marks along a ruler set the scale.

use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::geom::Point;
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::stats::{Reading, gradient, summarise};
use tracker_core::synth::Noise;

/// Pixels for each metre.
const METRE: f64 = 740.0;
const FRAMES: usize = 31;
const RATE: f64 = 30.0;
/// Metres a second, upwards.
const SPEED: f64 = 0.8;

fn time(frame: usize) -> f64 {
    frame as f64 / RATE
}

/// Metres above the middle of the picture.
fn height(time: f64) -> f64 {
    SPEED * time - 0.4
}

/// A steady ball beside a ruler with a mark every tenth of a metre. Only the clicks on the
/// ruler are out. None if they did not settle a correction.
fn filmed(rng: &mut Noise) -> Option<Analysis> {
    let see = |x: f64, y: f64| Point::new(960.0 + x * METRE, 540.0 - y * METRE);
    let marks: Vec<Point> = (0..8)
        .map(|i| see(0.0, 0.1 * f64::from(i) - 0.35))
        .map(|p| p + Point::new(rng.gaussian(), rng.gaussian()) * 0.5)
        .collect();
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 1920,
        height: 1080,
        frames: FRAMES,
        rate: RATE,
    });
    project.calibration = project
        .calibration
        .with_marks(&marks, 0.1)
        .ok()?
        .calibration;
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 0..FRAMES {
        let at = see(0.1, height(time(frame)));
        project.put(0, frame, Mark::by_hand(time(frame), at, 9.0));
    }
    let analysis = project.analyse(&project.objects[0]).unwrap();
    analysis.scale_error.is_infinite().then_some(analysis)
}

#[test]
fn readings_are_as_uncertain_as_the_table_says() {
    let mut rng = Noise::new(61);
    let analysis = (0..20).find_map(|_| filmed(&mut rng)).unwrap();
    for quantity in [Quantity::X, Quantity::Y, Quantity::Vy, Quantity::Speed] {
        let (times, readings) = analysis.readings(quantity);
        let rows = analysis.rows.iter();
        let table = rows.filter_map(|row| Some((row.state.time, analysis.value(row, quantity)?)));
        let table: Vec<_> = table.collect();
        assert_eq!(times.len(), table.len());
        for ((time, reading), (at, value)) in times.iter().zip(&readings).zip(table) {
            assert_eq!((*time, reading.value), (at, value.value));
            let apart = (reading.sigma() - value.sigma).abs();
            assert!(
                apart <= 1e-9 * value.sigma,
                "{quantity:?} {reading:?} {value:?}"
            );
        }
    }
}

#[test]
fn a_gradient_and_a_mean_hold_with_marks_along_a_ruler() {
    const RUNS: usize = 600;
    let mut rng = Noise::new(62);
    let (mut inside, mut read) = ([0; 2], 0);
    let mut apart = 0;
    for _ in 0..RUNS {
        let Some(analysis) = filmed(&mut rng) else {
            continue;
        };
        read += 1;
        let (times, places) = analysis.readings(Quantity::Y);
        let (_, speeds) = analysis.readings(Quantity::Vy);
        let slope = gradient(&times, &places, time(15), 7).unwrap().reading;
        let holds = |found: &Reading| (found.value - SPEED).abs() < 1.96 * found.sigma();
        inside[0] += usize::from(holds(&slope));
        inside[1] += usize::from(holds(&summarise(&speeds).unwrap().mean));
        // As if each speed had a ruler of its own.
        let own: Vec<Reading> = (0..speeds.len())
            .map(|i| Reading::new(speeds[i].value, speeds[i].sigma(), i))
            .collect();
        apart += usize::from(holds(&summarise(&own).unwrap().mean));
    }
    let share = |n: usize| n as f64 / read as f64;
    println!(
        "PASSMARK marks on a ruler, {read} of {RUNS}: gradient {:.3}, mean speed {:.3}, not shared {:.3}",
        share(inside[0]),
        share(inside[1]),
        share(apart)
    );
    assert!(read > RUNS * 9 / 10, "{read}");
    assert!(
        inside.iter().all(|n| share(*n) >= 0.92),
        "{inside:?} of {read}"
    );
    // Otherwise this test would prove nothing.
    assert!(share(apart) < 0.8, "{apart} of {read}");
}
