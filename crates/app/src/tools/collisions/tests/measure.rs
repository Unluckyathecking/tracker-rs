//! A measurement: how often the ± of the momentum holds the true value.
//!
//! 1000 made-up collisions, one for each of the seeds 0 to 999, with masses, speeds, bounce,
//! friction, number of frames and length of the push drawn anew for each. Every place, both
//! ends of the known length and both masses are off by chance, by as much as the program
//! allows for. So this tests the arithmetic, and not whether people click that well.
//!
//! It is no test, as nothing may be adjusted until it passes. Run it with
//! `cargo test -p tracker-app --lib --locked -- --ignored --nocapture how_often`.
//!
//! # What is good enough, written down before the first run
//!
//! A ± is worked out as 1.96 standard uncertainties, so it should hold the true value
//! in 95 % of the collisions. With 1000 of them chance moves that by 0.7 %.
//!
//! 1. The momentum before, the momentum after and the change, each along x and along y, are
//!    held in at least 93 % of the collisions that have a result.
//! 2. At least 95 % of the collisions have a result.
//! 3. Momentum is always kept here, and is said to have changed in no more than 7 %.
//!
//! More than 98 % is no failure, but says that the ± is wider than it has to be. It is
//! expected in part, as the core allows for more friction than most of these have.
//!
//! For followed objects the window shows no ±. The second count is of what it would be if
//! it did, with places as strongly linked as the core allows for. It has no limit to meet.
//!
//! # What came of the one run
//!
//! All three were met, and nothing was changed after it. 975 of 1000 had a result. Held were:
//!
//! | | before | after | change |
//! |---|---|---|---|
//! | along x | 96.2 % | 95.8 % | 94.6 % |
//! | along y | 98.3 % | 98.2 % | 97.4 % |
//!
//! Momentum was wrongly said to have changed in 3.5 %. Along y, where nothing moves, the ±
//! before and after is a little wider than it has to be. For followed objects it would
//! have held only 61 % to 70 %, which is why the window shows none for them.

use super::count::{BOUNCE, Case};
use super::*;
use std::ops::Range;

/// The only seeds to draw. Others are kept for later checks.
pub const SEEDS: Range<u64> = 0..1000;

/// A made-up collision, and what is left of the seed's chance for its errors.
pub fn any(seed: u64) -> (Case, Noise) {
    assert!(SEEDS.contains(&seed));
    let mut noise = Noise::new(seed);
    let mut between = |least: f64, most: f64| least + (most - least) * noise.uniform();
    let masses = [between(0.1, 0.5), between(0.1, 0.5)];
    let one = between(0.4, 1.2);
    let other = between(-0.6, (one - 0.4).min(0.3));
    let bounce = between(0.0, 1.0);
    // From the momentum that is kept, and how fast they part.
    let middle = (masses[0] * one + masses[1] * other) / (masses[0] + masses[1]);
    let parting = bounce * (one - other) / (masses[0] + masses[1]);
    let after = [middle - masses[1] * parting, middle + masses[0] * parting];
    let case = Case {
        masses,
        speeds: [[one, other], after],
        friction: between(0.0, 0.15),
        lasts: between(0.0, 2.0),
        each: between(10.0, 30.0) as usize,
        apart: 60.0,
        ..BOUNCE
    };
    (case, noise)
}

/// The masses as they were read from a balance that is good to ± 1 %.
fn weigh_badly(session: &mut Session, case: &Case, noise: &mut Noise) {
    for (place, real) in case.masses.into_iter().enumerate() {
        let read = real * (1.0 + 0.01 / 1.96 * noise.gaussian());
        weigh(session, place, Measured::new(read, read * 0.01 / 1.96));
    }
}

/// Or what is counted as true would not be.
#[test]
fn without_errors_the_true_momentum_is_found() {
    for seed in SEEDS.take(100) {
        let (case, mut noise) = any(seed);
        let case = Case {
            errors: 0.0,
            ..case
        };
        let [before, _, after, _] = case.real();
        assert!((before - after).abs() < 1e-12, "seed {seed}");
        let found = collision(&case.session(&mut noise));
        for total in [found.before.total, found.after.total] {
            let off = (total.momentum.x.value - before).abs();
            assert!(off < 0.008, "seed {seed}: {off} of {before}");
            assert!(total.momentum.y.value.abs() < 1e-9, "seed {seed}");
        }
    }
}

const NAMES: [&str; 6] = [
    "before, along x",
    "after, along x",
    "change, along x",
    "before, along y",
    "after, along y",
    "change, along y",
];

#[test]
#[ignore = "a measurement to run by hand, and no test"]
fn how_often_the_uncertainty_holds_the_true_momentum() {
    for followed in [None, Some(0.85)] {
        let (mut held, mut found, mut differ) = ([0u32; 6], 0u32, 0u32);
        let mut widths = Vec::new();
        for seed in SEEDS {
            let (case, mut noise) = any(seed);
            let case = Case { followed, ..case };
            let mut session = case.session(&mut noise);
            weigh_badly(&mut session, &case, &mut noise);
            let Some(Ok(one)) = reading(&session).collision else {
                continue;
            };
            found += 1;
            differ += u32::from(one.momentum == Verdict::Differ);
            let (p, q) = (one.before.total.momentum, one.after.total.momentum);
            let change = one.momentum_change;
            let shown = [p.x, q.x, change.x, p.y, q.y, change.y];
            let [before, _, after, _] = case.real();
            let real = [before, after, 0.0, 0.0, 0.0, 0.0];
            for ((held, shown), real) in held.iter_mut().zip(shown).zip(real) {
                *held += u32::from((shown.value - real).abs() <= 1.96 * shown.sigma);
            }
            widths.push(1.96 * change.x.sigma);
        }
        let percent = |count: u32, of: u32| 100.0 * f64::from(count) / f64::from(of.max(1));
        let all = SEEDS.count() as u32;
        let kind = followed.map_or("by hand", |_| "followed, not shown in the window");
        println!("Places {kind}: {found} of {all} have a result");
        for (name, held) in NAMES.iter().zip(held) {
            println!(
                "  {name}: {held} of {found} held, {:.1} %",
                percent(held, found)
            );
        }
        println!(
            "  said to have changed: {differ}, {:.1} %",
            percent(differ, found)
        );
        widths.sort_by(f64::total_cmp);
        println!(
            "  median ± of the change along x: {:.4} kg m/s",
            widths[widths.len() / 2]
        );
        if followed.is_none() {
            let is_held = held.iter().all(|held| percent(*held, found) >= 93.0);
            let is_found = percent(found, all) >= 95.0;
            let is_quiet = percent(differ, found) <= 7.0;
            println!("  good enough: held {is_held}, found {is_found}, quiet {is_quiet}");
        }
    }
}
