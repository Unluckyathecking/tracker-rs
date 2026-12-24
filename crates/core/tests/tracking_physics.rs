//! From pictures to physics: rendered throws through tracking, fits and
//! derivatives, with real compression and uneven timing.

mod wider;

use tracker_core::fit::{Datum, Model, fit};
use tracker_core::geom::{Measured, Point};
use tracker_core::kinematics::{DEFAULT_WINDOW, Sample, differentiate};
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::track::{Guess, Object, Tracker};
use tracker_core::video::{Codec, Picture, Video, encode};
use wider::wider;

const G: f64 = 9.81;
/// Pixels to a metre.
const SCALE: f64 = 260.0;

/// Uneven, as phones record.
fn time(k: usize) -> f64 {
    let k = k as f64;
    (k + 0.3 * (1.7 * k).sin()) / 60.0
}
const TIME: &str = "(N+0.3*sin(1.7*N))/60";

/// One second up and down, in picture pixels with y down.
fn throw(t: f64) -> Pose {
    let up = 0.5 * G * t - 0.5 * G * t * t;
    let centre = Point::new(80.3 + 1.6 * SCALE * t, 400.6 - SCALE * up);
    let angle = 5.0 * t;
    Pose { centre, angle }
}

/// `g` from a parabola through the tracked heights, in metres.
fn measured_g(points: &[(f64, Point)]) -> (f64, f64) {
    let data: Vec<Datum> = points
        .iter()
        .map(|(time, p)| Datum {
            time: *time,
            value: -p.y / SCALE,
            sigma: 1.0,
        })
        .collect();
    let a = fit(Model::Parabola, &data).unwrap().parameters[2];
    (-a.value, a.sigma)
}

fn per_axis_rms(errors: impl Iterator<Item = f64>) -> f64 {
    let (n, sum) = errors.fold((0.0, 0.0), |(n, s), e| (n + 1.0, s + e * e));
    (sum / (2.0 * n)).sqrt()
}

#[test]
fn a_noisy_throw_gives_g() {
    let scene = Scene {
        noise: 5.0,
        ..Scene::default()
    };
    let first = scene.render(throw(0.0), 0);
    let rough = throw(0.0).centre + Point::new(4.0, -3.0);
    // The ball, if its marking is offered too.
    let object = match Object::guess(&first, rough) {
        Guess::Clear(object) => object,
        Guess::Unclear(offered) => {
            let larger = |a: &&Object, b: &&Object| a.radius.total_cmp(&b.radius);
            *offered.iter().max_by(larger).unwrap()
        }
        other => panic!("{other:?}"),
    };
    let mut tracker = Tracker::new(&first, wider(object), 0.0).unwrap();
    let points: Vec<_> = (1..60)
        .map(|k| {
            let picture = scene.render(throw(time(k)), k as u64);
            (time(k), tracker.step(picture, time(k)).unwrap().centre)
        })
        .collect();
    let (g, sigma) = measured_g(&points);
    println!("PASSMARK g from a noisy throw {g:.4} +- {sigma:.4} (9.81 within 0.5 %)");
    assert!((g / G - 1.0).abs() < 0.005);
}

#[test]
fn a_compressed_clip_keeps_its_accuracy() {
    let path = std::env::temp_dir().join(format!("tracker-throw-{}.mp4", std::process::id()));
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let pictures = (0..60).map(|k| scene.render(throw(time(k)), k as u64));
    encode(
        &path,
        60.0,
        Codec::Mpeg4 { quality: 3 },
        Some(TIME),
        pictures,
    )
    .unwrap();
    let video = Video::open(&path).unwrap();
    let mut frames = video.frames(0, Picture::Yuv).unwrap();
    let first = frames.next().unwrap().unwrap().into_yuv().unwrap();
    let object = Object::sized(&first, throw(0.0).centre, scene.radius);
    let mut tracker = Tracker::new(&first, wider(object), 0.0).unwrap();
    let points: Vec<_> = frames
        .map(|frame| {
            let frame = frame.unwrap();
            let time = frame.time;
            let fix = tracker.step(frame.into_yuv().unwrap(), time).unwrap();
            (time, fix.centre)
        })
        .collect();
    std::fs::remove_file(&path).unwrap();
    let error = per_axis_rms(
        points
            .iter()
            .zip(1..)
            .map(|((_, p), k)| p.distance(throw(time(k)).centre)),
    );
    let (g, sigma) = measured_g(&points);
    println!("PASSMARK compressed RMS {error:.4} px (at most 0.15), g {g:.4} +- {sigma:.4}");
    assert!(error <= 0.15);
    assert!((g / G - 1.0).abs() < 0.005);
}

/// Two hundred short throws over different scenery: how often do the stated
/// intervals hold the truth at the middle of each?
#[test]
fn stated_intervals_hold_for_tracked_motion() {
    const RUNS: u64 = 200;
    const HALF: usize = 6;
    let run = |seed: u64| -> [bool; 6] {
        let mut rng = Noise::new(9000 + seed);
        let scene = Scene {
            width: 320,
            height: 240,
            radius: 12.0 + 8.0 * rng.uniform(),
            noise: 5.0,
            ..Scene::default()
        };
        let middle = Point::new(140.0 + 40.0 * rng.uniform(), 100.0 + 40.0 * rng.uniform());
        let velocity = Point::new(300.0 * (rng.uniform() - 0.5), 300.0 * (rng.uniform() - 0.5));
        let fall = Point::new(0.0, 1500.0);
        let spin = 6.0 * (rng.uniform() - 0.5);
        let t0 = time(HALF);
        let truth = |t: f64| middle + velocity * (t - t0) + fall * (0.5 * (t - t0).powi(2));
        let pose = |t: f64| Pose {
            centre: truth(t),
            angle: spin * t,
        };
        let picture = |k: usize| scene.render(pose(time(k)), seed * 100 + k as u64);
        let first = picture(0);
        let object = Object::sized(&first, truth(time(0)), scene.radius);
        let mut tracker = Tracker::new(&first, wider(object), time(0)).unwrap();
        let samples: Vec<Sample> = (1..=2 * HALF)
            .map(|k| {
                let fix = tracker.step(picture(k), time(k)).unwrap();
                Sample {
                    time: time(k),
                    position: fix.centre,
                    cov: fix.cov,
                }
            })
            .collect();
        let states = differentiate(&samples, DEFAULT_WINDOW);
        let (start, state) = (states[0], states[HALF - 1]);
        let (v, a) = (state.velocity.unwrap(), state.acceleration.unwrap());
        let holds = |m: Measured, truth: f64| (m.value - truth).abs() < 1.96 * m.sigma;
        // An error in the clicked view moves the whole track, so ask how far the
        // object went rather than where it is.
        let path = truth(t0) - truth(time(1));
        let change = |from: Measured, to: Measured| {
            Measured::new(to.value - from.value, to.sigma.hypot(from.sigma))
        };
        [
            holds(change(start.position.x, state.position.x), path.x),
            holds(change(start.position.y, state.position.y), path.y),
            holds(v.x, velocity.x),
            holds(v.y, velocity.y),
            holds(a.x, fall.x),
            holds(a.y, fall.y),
        ]
    };
    let results: Vec<[bool; 6]> = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..8)
            .map(|part| {
                scope.spawn(move || {
                    (0..RUNS)
                        .filter(|s| s % 8 == part)
                        .map(run)
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    for (kind, name) in ["distance moved", "speed", "acceleration"]
        .iter()
        .enumerate()
    {
        let held = results
            .iter()
            .flat_map(|r| &r[2 * kind..2 * kind + 2])
            .filter(|h| **h)
            .count();
        let share = 100.0 * held as f64 / (2 * RUNS) as f64;
        println!(
            "PASSMARK tracked {name}: 95 % intervals hold {share:.1} % of the time (90 to 98)"
        );
        assert!((90.0..=98.0).contains(&share));
    }
}
