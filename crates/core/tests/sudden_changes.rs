//! One sudden change must not make every place in a track look uncertain, and a track
//! that is rough everywhere must still get the ± it needs.

use tracker_core::geom::{Cov2, Point};
use tracker_core::kinematics::{DEFAULT_WINDOW, Sample, differentiate_runs};
use tracker_core::synth::Noise;

const RATE: f64 = 30.0;
/// Real scatter, and three times less than that as stated.
const SCATTER: f64 = 0.1;
const STATED: f64 = 0.033;
const TRIALS: u64 = 600;

/// Place at a number of frames from the change.
type Motion = fn(f64) -> f64;

/// Hangs still, then falls.
fn release(k: f64) -> f64 {
    4.0 * k.max(0.0).powi(2)
}

fn bounce(k: f64) -> f64 {
    k * k + if k < 0.0 { 24.0 * k } else { -17.0 * k }
}

/// Caught in a tenth of a second.
fn catch(k: f64) -> f64 {
    if k < 0.0 {
        16.0 * k
    } else {
        let slowing = k.min(3.0);
        16.0 * (slowing - slowing * slowing / 6.0)
    }
}

/// One of two trolleys that run into each other.
fn collision(k: f64) -> f64 {
    if k < 0.0 { 8.0 * k } else { 2.4 * k }
}

/// Hits a wall every eight frames, so half of all five-point windows hold a hit.
fn rattle(k: f64) -> f64 {
    15.0 * (k.rem_euclid(16.0) - 8.0).abs()
}

fn steady(k: f64) -> f64 {
    3.0 * k
}

struct Scene {
    name: &'static str,
    motion: Motion,
    count: usize,
    /// Share of the clip before the change.
    at: f64,
    /// Real scatter before and after the change, over the usual.
    rough: [f64; 2],
}

fn scene(name: &'static str, motion: Motion, count: usize) -> Scene {
    Scene {
        name,
        motion,
        count,
        at: 0.5,
        rough: [1.0; 2],
    }
}

/// Before and after the change: how many 95 % intervals of places hold, and the typical ±
/// over the real one.
fn places(scene: &Scene, clicks: usize) -> [(f64, f64); 2] {
    let mut held = [(0.0, 0.0); 2];
    let mut sizes = [Vec::new(), Vec::new()];
    for seed in 0..TRIALS {
        let mut rng = Noise::new(52_000 + seed);
        let change = scene.at * scene.count as f64 - 0.5 + rng.uniform();
        // Frame times wander.
        let frames: Vec<f64> = (0..scene.count)
            .map(|i| i as f64 + 0.3 * rng.uniform() - change)
            .collect();
        let samples: Vec<Sample> = frames
            .iter()
            .map(|k| {
                let error = SCATTER * scene.rough[usize::from(*k >= 0.0)] * rng.gaussian();
                Sample {
                    time: k / RATE,
                    position: Point::new(0.0, (scene.motion)(*k) + error),
                    cov: Cov2::round(STATED),
                }
            })
            .collect();
        let runs: Vec<&[Sample]> = samples.chunks(scene.count.div_ceil(clicks)).collect();
        let states = differentiate_runs(&runs, DEFAULT_WINDOW).concat();
        for (k, state) in frames.iter().zip(states) {
            let side = usize::from(*k >= 0.0);
            let (found, truth) = (state.position.y, (scene.motion)(*k));
            let is_held = (found.value - truth).abs() < 1.96 * found.sigma;
            held[side].0 += f64::from(u8::from(is_held));
            held[side].1 += 1.0;
            sizes[side].push(found.sigma / (SCATTER * scene.rough[side]));
        }
    }
    let result = [0, 1].map(|side| {
        sizes[side].sort_by(f64::total_cmp);
        let middle = sizes[side][sizes[side].len() / 2];
        (100.0 * held[side].0 / held[side].1, middle)
    });
    let [(before, wide), (after, wider)] = result;
    println!(
        "PASSMARK {} over {} frames, {clicks} clicks: {before:.1} and {after:.1} % held, {wide:.2} and {wider:.2} times the real scatter",
        scene.name, scene.count
    );
    result
}

/// Without cutting the track at the change, these are 2 to 90 times too wide.
#[test]
fn places_beside_a_sudden_change_keep_their_size() {
    for (name, motion) in [
        ("release", release as Motion),
        ("bounce", bounce),
        ("collision", collision),
        ("rattle", rattle),
    ] {
        for (count, most) in [(16, 1.8), (24, 1.6), (48, 1.6)] {
            // This one also hits the wall within four frames of each end. Too few points
            // are left beyond such a hit to tell it from noise, so the ± stays too wide.
            let hits_near_an_end = name == "rattle" && count == 24;
            for (held, size) in places(&scene(name, motion, count), 1) {
                assert!(held >= 92.0, "{name} {count}: {held}");
                assert!(hits_near_an_end || size < most, "{name} {count}: {size}");
            }
        }
    }
    for (held, size) in places(&scene("catch", catch, 48), 1) {
        assert!(held >= 92.0 && size < 1.8, "catch: {held} {size}");
    }
}

/// An object held still is easier to follow than one that falls.
#[test]
fn each_side_of_a_change_has_its_own_scatter() {
    for at in [0.3, 0.5, 0.7] {
        for count in [16, 24, 48] {
            let held_still = Scene {
                at,
                rough: [0.2, 1.0],
                ..scene("release from rest", release, count)
            };
            let [still, falling] = places(&held_still, 1);
            assert!(still.0 >= 92.0 && falling.0 >= 92.0, "{at} {count}");
            assert!(falling.1 < 3.0, "{at} {count}: {}", falling.1);
        }
    }
}

/// Where too few points are left to tell, the ± stays too wide, never too narrow.
#[test]
fn very_short_clips_are_never_too_sure() {
    for count in 5..=15 {
        for at in [0.3, 0.5, 0.8] {
            for (name, motion) in [("release", release as Motion), ("collision", collision)] {
                let short = Scene {
                    at,
                    ..scene(name, motion, count)
                };
                for (held, _) in places(&short, 1) {
                    assert!(held >= 92.0, "{name} {count} {at}: {held}");
                }
            }
        }
    }
}

#[test]
fn a_rough_track_without_a_change_keeps_a_large_uncertainty() {
    for rough in [1.0, 10.0] {
        for count in [8, 12, 24, 48] {
            for clicks in [1, 2] {
                let rough = Scene {
                    rough: [rough; 2],
                    ..scene("steady motion", steady, count)
                };
                for (held, size) in places(&rough, clicks) {
                    if (count, clicks) == (8, 2) {
                        // KNOWN SHORTFALL, not a pass: with no run of five points there is
                        // nothing to judge the scatter by, and the stated one is taken. That
                        // is 3 and 30 times too small here, so 48 and 5 % hold.
                        assert!(held < 92.0, "mended, so take this out: {held}");
                        continue;
                    }
                    assert!((92.0..=99.0).contains(&held), "{count} {clicks}: {held}");
                    assert!((0.9..=1.6).contains(&size), "{count} {clicks}: {size}");
                }
            }
        }
    }
}

/// A new click changes nothing real, so the runs on each side of it share their scatter.
#[test]
fn a_change_after_a_new_click_is_found_too() {
    let clicked = Scene {
        at: 0.75,
        ..scene("release", release, 40)
    };
    for (held, size) in places(&clicked, 2) {
        assert!(held >= 92.0 && size < 1.8, "{held} {size}");
    }
}
