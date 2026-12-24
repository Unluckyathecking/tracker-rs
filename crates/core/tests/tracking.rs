//! Tracking rendered scenes whose true motion is known.

mod wider;

use tracker_core::geom::Point;
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::track::{Fix, Miss, Object, Tracker};
use wider::wider;

type Step = Result<Fix, Miss>;

/// Track from a click exactly on the centre. Returns the truth beside each step.
fn follow(scene: &Scene, poses: &[(f64, Pose)], seed: u64) -> Vec<(Point, Step)> {
    let picture = |k: usize| scene.render(poses[k].1, seed * 1000 + k as u64);
    let first = picture(0);
    let object = Object::sized(&first, poses[0].1.centre, scene.radius);
    let mut tracker = Tracker::new(&first, wider(object), poses[0].0).unwrap();
    (1..poses.len())
        .map(|k| (poses[k].1.centre, tracker.step(picture(k), poses[k].0)))
        .collect()
}

fn rms(steps: &[(Point, Step)]) -> f64 {
    let errors: Vec<f64> = steps
        .iter()
        .map(|(truth, step)| step.expect("found").centre.distance(*truth))
        .collect();
    // Per axis, as uncertainties are.
    (errors.iter().map(|e| e * e).sum::<f64>() / (2 * errors.len()) as f64).sqrt()
}

/// A throw across the picture at up to 25 pixels a frame.
fn throw(count: usize, spin: f64, start: Point) -> Vec<(f64, Pose)> {
    (0..count)
        .map(|k| {
            let k = k as f64;
            let centre = start + Point::new(11.3 * k, -21.0 * k + 0.55 * k * k);
            let angle = 0.4 + spin * k;
            (k / 30.0, Pose { centre, angle })
        })
        .collect()
}

fn scenes(noise: f64) -> Vec<Vec<(Point, Step)>> {
    let cases: Vec<(f64, f64, u64)> = [12.0, 15.0, 20.0]
        .into_iter()
        .flat_map(|radius| [0.0, 0.05, 0.2].map(|spin| (radius, spin)))
        .zip(0..)
        .map(|((radius, spin), seed)| (radius, spin, seed))
        .collect();
    std::thread::scope(|scope| {
        let runs: Vec<_> = cases
            .into_iter()
            .map(|(radius, spin, seed)| {
                scope.spawn(move || {
                    let scene = Scene {
                        radius,
                        noise,
                        ..Scene::default()
                    };
                    let start = Point::new(60.37 + 0.21 * seed as f64, 350.81);
                    follow(&scene, &throw(40, spin, start), seed)
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    })
}

#[test]
fn clean_scenes_are_tracked_to_a_fiftieth_of_a_pixel() {
    for steps in scenes(0.0) {
        let error = rms(&steps);
        println!("PASSMARK clean RMS {error:.4} px (at most 0.02)");
        assert!(error <= 0.02);
    }
}

#[test]
fn noisy_scenes_are_tracked_to_a_tenth_of_a_pixel() {
    for steps in scenes(5.0) {
        let error = rms(&steps);
        println!("PASSMARK noise 5 RMS {error:.4} px (at most 0.1)");
        assert!(error <= 0.1);
    }
}

/// Random throws, with or without a post hiding the ball for five frames or more.
fn hidden(post: bool) -> Vec<Vec<(Point, Step)>> {
    let run = |seed: u64| {
        let mut rng = Noise::new(seed + 77);
        let radius = 12.0 + 8.0 * rng.uniform();
        let speed = 5.0 + 9.0 * rng.uniform();
        let spin = 0.3 * (rng.uniform() - 0.5);
        let left = 230.0 + 60.0 * rng.uniform();
        let wide = 2.0 * radius + (5.0 + 4.0 * rng.uniform()) * speed;
        let scene = Scene {
            height: 240,
            radius,
            noise: 3.0,
            post: post.then_some((left, left + wide)),
            ..Scene::default()
        };
        let start = Point::new(40.0 + 30.0 * rng.uniform(), 70.0 + 60.0 * rng.uniform());
        let rise = 2.0 * (rng.uniform() - 0.5);
        let count = ((700.0 - start.x) / speed) as usize;
        let poses: Vec<_> = (0..count)
            .map(|k| {
                let k = k as f64;
                let centre = start + Point::new(speed * k, rise * k + 0.02 * k * k);
                (
                    k / 30.0,
                    Pose {
                        centre,
                        angle: spin * k,
                    },
                )
            })
            .collect();
        // Without a post, stop before the ball leaves the picture.
        let last = 640.0 - 1.5 * radius;
        let seen = poses
            .iter()
            .filter(|(_, p)| post || (p.centre.x < last && p.centre.y < 240.0 - 1.5 * radius))
            .copied()
            .collect::<Vec<_>>();
        follow(&scene, &seen, seed)
    };
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..50).map(|seed| scope.spawn(move || run(seed))).collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    })
}

#[test]
fn a_hidden_ball_is_never_confidently_misplaced() {
    let (mut worst, mut wrong, mut regained): (f64, usize, usize) = (0.0, 0, 0);
    for (seed, steps) in hidden(true).iter().enumerate() {
        for (k, (truth, step)) in steps.iter().enumerate() {
            if let Ok(fix) = step {
                let error = fix.centre.distance(*truth);
                worst = worst.max(error);
                if error > 3.0 {
                    wrong += 1;
                    println!("scene {seed} step {k}: {error:.1} px off, {fix:?}");
                }
            }
        }
        let missed = steps.iter().position(|s| s.1.is_err());
        let after = missed.map_or(&[][..], |m| &steps[m..]);
        regained += usize::from(after.iter().any(|s| s.1.is_ok()));
    }
    println!(
        "PASSMARK hidden: worst accepted error {worst:.2} px, {wrong} wrong, {regained} of 50 picked up again"
    );
    assert_eq!(wrong, 0);
    assert!(regained >= 40);
}

#[test]
fn a_ball_in_plain_view_is_not_doubted() {
    let runs = hidden(false);
    let doubted = runs
        .iter()
        .filter(|steps| steps.iter().any(|s| s.1.is_err()))
        .count();
    println!("PASSMARK plain view: {doubted} of 50 scenes flagged (at most 2)");
    assert!(doubted <= 2);
}

/// Going back through a clip is the same motion with time running the other way.
#[test]
fn a_fast_ball_is_followed_as_well_backwards() {
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    // Further each time than would be searched without knowing its speed.
    let poses = |direction: f64| -> Vec<(f64, Pose)> {
        [20.3, 80.3, 170.3, 290.3, 440.3, 610.3]
            .into_iter()
            .zip(0..)
            .map(|(x, k)| {
                let pose = Pose {
                    centre: Point::new(x, 200.0),
                    angle: 0.05 * f64::from(k * k),
                };
                (direction * f64::from(k) / 30.0, pose)
            })
            .collect()
    };
    let forwards = follow(&scene, &poses(1.0), 5);
    assert!(rms(&forwards) < 0.1);
    assert_eq!(forwards, follow(&scene, &poses(-1.0), 5));
}
