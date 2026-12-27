//! A camera that is held in the hand, pans or zooms must not change what comes out, beyond
//! what the ± says.
//!
//! The limits were written down before any of this was scored: 95 % ranges hold the truth at
//! least 93 % of the time for places, speeds and accelerations alike.

mod moved;

use moved::{By, How, Moves, filmed};
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::project::Project;
use tracker_core::synth::Noise;

const HOLDS: f64 = 0.93;

const GROUPS: [(&str, [Quantity; 2]); 3] = [
    ("places", [Quantity::X, Quantity::Y]),
    ("speeds", [Quantity::Vx, Quantity::Vy]),
    ("accelerations", [Quantity::Ax, Quantity::Ay]),
];

/// Part of the ranges that hold the truth, and their middle size, for each group.
fn held(how: &How, seeds: std::ops::Range<u64>) -> [(f64, f64); 3] {
    let mut within = [(0usize, 0usize); 3];
    let mut sizes: [Vec<f64>; 3] = Default::default();
    for seed in seeds {
        let clip = filmed(&mut Noise::new(seed), how);
        let project = &clip.project;
        let analysis = match project.analyse(&project.objects[0]) {
            Ok(analysis) => analysis,
            Err(why) => panic!("{seed}: {why}"),
        };
        let first = analysis.rows[0].video_time;
        let start = clip.throw.at(first)[0];
        for row in &analysis.rows {
            let truth = clip.throw.at(row.video_time);
            for (group, (_, quantities)) in GROUPS.iter().enumerate() {
                for (k, quantity) in quantities.iter().enumerate() {
                    let Some(found) = analysis.value(row, *quantity) else {
                        continue;
                    };
                    if found.sigma == 0.0 {
                        // The zero itself.
                        continue;
                    }
                    let truth = truth[group]
                        - if group == 0 {
                            start
                        } else {
                            Default::default()
                        };
                    let truth = [truth.x, truth.y][k];
                    let (hit, all) = &mut within[group];
                    *all += 1;
                    *hit += usize::from((found.value - truth).abs() <= 1.96 * found.sigma);
                    sizes[group].push(found.sigma);
                }
            }
        }
    }
    std::array::from_fn(|k| {
        sizes[k].sort_by(f64::total_cmp);
        let (hit, all) = within[k];
        (hit as f64 / all as f64, sizes[k][sizes[k].len() / 2])
    })
}

/// Clips for each case. This many show whether each number holds by itself, and take a minute.
/// Fewer are off by a few parts in a hundred by chance, as all points of a clip share errors,
/// so then those that were marked in the same way are judged together. `CLIPS=400` asks for all.
const ENOUGH: u64 = 400;
const CLIPS: u64 = 60;

fn check(moves: Moves) {
    let clips = std::env::var("CLIPS").map_or(CLIPS, |n| n.parse().unwrap());
    let mut from = 4200 + 1_000_000 * moves as u64;
    let mut bad = Vec::new();
    for (object, fixed) in [
        (By::Following, By::Following),
        (By::Following, By::Hand),
        (By::Hand, By::Following),
        (By::Hand, By::Hand),
    ] {
        let mut together = Vec::new();
        for (rate, count) in [(30.0, 2), (30.0, 4), (60.0, 2), (60.0, 4)] {
            let how = How {
                moves,
                rate,
                seconds: 1.0,
                object,
                fixed,
                // A pan needs others once the first are out of sight.
                count: match moves {
                    Moves::Pan => 2 * count + 2,
                    _ => count,
                },
            };
            let told = held(&how, from..from + clips);
            from += clips;
            let shares = told.map(|(share, _)| share);
            let sizes = told.map(|(_, size)| size);
            println!(
                "{moves:?} {rate} object {object:?} fixed {fixed:?} {:2}: {shares:.3?} {sizes:.4?}",
                how.count
            );
            together.push(shares);
        }
        if clips < ENOUGH {
            let mean = |k: usize| together.iter().map(|s| s[k]).sum::<f64>() / 4.0;
            together = vec![std::array::from_fn(mean)];
        }
        let is_bad = |shares: &[f64; 3]| shares.iter().any(|share| *share < HOLDS);
        let all = together.into_iter().filter(is_bad);
        bad.extend(all.map(|shares| (object, fixed, shares)));
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn still() {
    check(Moves::Still);
}

/// Fixed points on a clip whose camera stood still can only add their own error, and the ±
/// says how much.
#[test]
fn a_camera_that_stood_still_gets_no_worse_than_it_says() {
    let mut wider: Vec<f64> = Vec::new();
    let (mut within, mut all) = (0, 0);
    for seed in 4_000_000..4_000_060 {
        let how = How {
            moves: Moves::Still,
            rate: 30.0,
            seconds: 1.0,
            object: By::Following,
            fixed: By::Following,
            count: 4,
        };
        let project = filmed(&mut Noise::new(seed), &how).project;
        let steadied = project.analyse(&project.objects[0]).unwrap();
        let plain = Project {
            camera: None,
            ..project
        };
        let plain = plain.analyse(&plain.objects[0]).unwrap();
        for (a, b) in steadied.rows.iter().zip(&plain.rows).skip(1) {
            for quantity in GROUPS.iter().flat_map(|(_, quantities)| quantities) {
                let value = |analysis: &Analysis, row| analysis.value(row, *quantity);
                let (Some(a), Some(b)) = (value(&steadied, a), value(&plain, b)) else {
                    continue;
                };
                all += 1;
                within += usize::from((a.value - b.value).abs() <= 1.96 * a.sigma);
                wider.push(a.sigma / b.sigma);
            }
        }
    }
    wider.sort_by(f64::total_cmp);
    let middle = wider[wider.len() / 2];
    println!("{within} of {all}, ± {middle:.3} times as large");
    assert!(within as f64 >= 0.99 * all as f64, "{within} of {all}");
    assert!(middle < 1.2, "{middle}");
}

#[test]
fn shaken_by_hand() {
    check(Moves::Shake);
}

#[test]
fn turned_to_follow() {
    check(Moves::Pan);
}

#[test]
fn zoomed() {
    check(Moves::Zoom);
}
