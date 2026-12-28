//! A marked bounce in a clip whose camera moved.

#[allow(dead_code, reason = "only the flight is needed")]
mod bounced;
mod moved;

use bounced::Flight;
use moved::{By, Film, HEIGHT, METRE, Moves, WIDTH, spots};
use tracker_core::calibration::CalibrationError;
use tracker_core::geom::Point;
use tracker_core::project::{Bounce, CameraMoves, FixedPoint, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
/// `CLIPS=3000` asks for enough to tell a part in a hundred.
const CLIPS: u64 = 150;

/// A ball is dropped and comes up again, and its bounce is marked.
fn clip(noise: &mut Noise, moves: Moves) -> (Project, Flight) {
    let flight = Flight::drop(0.9 + 0.3 * noise.uniform(), 0.7);
    let film = Film::new(noise, moves, RATE, RATE as usize);
    let at = |t: f64| {
        let place = flight.at(t).0;
        Point::new(
            WIDTH / 2.0 + METRE * (place.x - 0.7),
            0.85 * HEIGHT - METRE * place.y,
        )
    };
    let mut project = film.project();
    project.calibration.scale = Some(film.length(noise));
    project.calibration.unit = "m".into();
    let points = spots(noise, 6, moves).into_iter().map(|at| FixedPoint {
        marks: film.marks(noise, By::Following, 0, 1.0, false, |_| at),
    });
    project.camera = Some(CameraMoves {
        frame: film.chosen,
        axes_in: None,
        points: points.collect(),
    });
    project.objects.push(TrackedObject {
        marks: film.marks(noise, By::Following, 0, 1.0, true, at),
        bounces: vec![Bounce::after((flight.hits[0].0 * RATE) as usize)],
        ..TrackedObject::new("Ball")
    });
    (project, flight)
}

#[test]
fn the_speeds_beside_it_hold_the_truth() {
    let clips = std::env::var("CLIPS").map_or(CLIPS, |n| n.parse().unwrap());
    for (k, moves) in [Moves::Shake, Moves::Pan, Moves::Zoom]
        .into_iter()
        .enumerate()
    {
        let (mut held, mut all) = ([0u32, 0], 0u32);
        for seed in 0..clips {
            let mut noise = Noise::new(8_100_000 + 10_000 * k as u64 + seed);
            let (project, flight) = clip(&mut noise, moves);
            let analysis = project.analyse(&project.objects[0]).unwrap();
            let bounce = &analysis.bounces()[0];
            let truth = [flight.before(0), flight.at(flight.hits[0].0).1];
            all += 1;
            for side in 0..2 {
                let found = bounce.speeds[side].expect("a speed");
                let truth = truth[side].x.hypot(truth[side].y);
                held[side] += u32::from((found.value - truth).abs() <= 1.96 * found.sigma);
                assert!(found.sigma < 0.1 * truth, "{moves:?} {seed}: {found:?}");
            }
        }
        let shares = held.map(|held| f64::from(held) / f64::from(all));
        println!("{moves:?}: {shares:.3?}");
        // The limit is 0.93. So few clips are off by a few parts in a hundred by chance.
        assert!(
            shares.iter().all(|share| *share >= 0.9),
            "{moves:?} {shares:?}"
        );
    }
}

/// The program looks for bounces on the picture itself, so it says that it cannot.
#[test]
fn none_is_proposed() {
    let (project, _) = clip(&mut Noise::new(8_200_000), Moves::Shake);
    let proposed = project.propose_bounces(&project.objects[0]);
    assert_eq!(proposed.unwrap_err(), CalibrationError::CameraMoves);
}
