//! Clips with one mistake in each.

use super::clips::{self, Camera, G, Practical, between, camera, film, pick};
use super::{CLIPS, SEED, kind, notes, rescaled, told};
use std::collections::BTreeMap;
use tracker_core::advice::Fix;
use tracker_core::project::Project;
use tracker_core::synth::Noise;

/// A clip with something wrong, and what a user who checks it would find.
pub struct Mistake {
    pub project: Project,
    pub fix: Fix,
    pub mended: Project,
}

/// Runs of one mistake.
pub struct Tally {
    /// Clips with the right note.
    pub right: usize,
    /// Clips that still have it once the mistake is mended.
    pub left: usize,
}

pub fn tally(name: &str, make: impl Fn(&mut Noise) -> Mistake) -> Tally {
    let mut rng = Noise::new(SEED + 1000);
    let mut tally = Tally { right: 0, left: 0 };
    let (mut kinds, mut example) = (BTreeMap::new(), None);
    for _ in 0..CLIPS {
        let made = make(&mut rng);
        let (right, others): (Vec<_>, Vec<_>) = notes(&made.project)
            .into_iter()
            .partition(|note| note.fix == made.fix);
        tally.right += usize::from(!right.is_empty());
        for note in others {
            *kinds.entry(kind(note.fix)).or_insert(0) += 1;
            example = Some(note);
        }
        let mut after = notes(&made.mended).into_iter();
        tally.left += usize::from(after.any(|note| kind(note.fix) == kind(made.fix)));
    }
    println!(
        "ADVICE {name}: found in {} of {CLIPS}, still there once mended in {}, other notes {}",
        tally.right,
        tally.left,
        told(&kinds)
    );
    if let Some(note) = example {
        println!("  other, such as {note:?}");
    }
    tally
}

fn falling(rng: &mut Noise) -> Practical {
    let limit = between(rng, 20.0, 60.0);
    if clips::chance(rng, 0.5) {
        clips::drop(rng, G, limit)
    } else {
        clips::throw(rng, G, limit)
    }
}

fn swinging(rng: &mut Noise) -> Practical {
    match pick(rng, &[0, 1, 2]) {
        0 => clips::ramp(rng, (2.0, 35.0)),
        1 => clips::pendulum(rng, G),
        _ => clips::spring(rng, (1.5, 8.0)),
    }
}

/// Filmed well, with the length of the scale then multiplied.
fn mistyped(rng: &mut Noise, practical: &Practical, by: f64) -> Mistake {
    let camera = camera(rng);
    let mended = film(rng, practical, camera);
    Mistake {
        project: rescaled(&mended, by),
        fix: Fix::CheckScale,
        mended,
    }
}

#[test]
fn a_length_in_the_wrong_unit() {
    for by in [100.0, 1000.0, 10.0, 0.01, 0.001, 0.1] {
        let found = tally(&format!("falling, lengths times {by}"), |rng| {
            let practical = falling(rng);
            mistyped(rng, &practical, by)
        });
        assert!(found.right * 100 >= 90 * CLIPS && found.left == 0);
    }
    for by in [100.0, 1000.0, 0.01, 0.001] {
        let found = tally(&format!("not falling, lengths times {by}"), |rng| {
            let practical = swinging(rng);
            mistyped(rng, &practical, by)
        });
        // A trolley that comes out a few metres wide could be a car.
        let least = if by == 100.0 { 70 } else { 95 };
        assert!(found.right * 100 >= least * CLIPS && found.left == 0);
    }
}

/// To name the units that would put it right would give the answer away.
#[test]
fn a_wrong_unit_is_asked_about_in_the_same_words_whichever_it_is() {
    let mut rng = Noise::new(SEED);
    let practical = clips::throw(&mut rng, G, 40.0);
    for by in [0.1, 10.0, 0.01, 100.0, 0.001, 1000.0] {
        let found = notes(&mistyped(&mut rng, &practical, by).project);
        assert_eq!(found.len(), 1, "{found:?}");
        let text = "Check the length that you typed for the scale. Is its unit right?";
        assert_eq!(found[0].text, text);
    }
}

#[test]
fn slow_motion_that_was_not_declared() {
    let found = tally("undeclared slow motion", |rng| {
        let practical = falling(rng);
        let (filmed, played) = pick(
            rng,
            &[
                (60.0, 30.0),
                (120.0, 30.0),
                (240.0, 30.0),
                (240.0, 24.0),
                (960.0, 30.0),
            ],
        );
        let camera = Camera {
            filmed,
            played,
            declared: false,
            ..camera(rng)
        };
        let project = film(rng, &practical, camera);
        let mut mended = project.clone();
        mended.filmed_at = Some(filmed);
        Mistake {
            project,
            fix: Fix::CheckFilmedAt,
            mended,
        }
    });
    assert!(found.right * 100 >= 90 * CLIPS && found.left == 0);
}

#[test]
fn a_camera_that_was_not_level() {
    let found = tally("camera tilted by 5 to 15 degrees", |rng| {
        let practical = falling(rng);
        let tilt = pick(rng, &[-1.0, 1.0]) * between(rng, 5.0, 15.0).to_radians();
        let camera = Camera {
            tilt,
            ..camera(rng)
        };
        let project = film(rng, &practical, camera);
        let mut mended = project.clone();
        mended.calibration.angle = tilt;
        Mistake {
            project,
            fix: Fix::CheckAxes,
            mended,
        }
    });
    assert!(found.right * 100 >= 80 * CLIPS && found.left == 0);
}
