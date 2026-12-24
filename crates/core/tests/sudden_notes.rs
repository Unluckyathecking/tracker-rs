//! The table says where a sudden change makes its speeds mean little.

mod throw;

use throw::{
    CLICK, Coverage, G, analyse, error, follow_errors, follow_linked, linked_errors, mark, project,
    time,
};
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::geom::Point;
use tracker_core::project::Mark;
use tracker_core::synth::Noise;

const SUDDEN: &str = "The motion seems to change suddenly";
const SHORT: &str = "points were followed from one click";

fn count(analysis: &Analysis, start: &str) -> usize {
    analysis.notes.iter().filter(|n| n.contains(start)).count()
}

/// A throw that is hit just before frame `at`, which adds `kick` pixels a frame downwards.
fn hit(at: f64, kick: f64, frame: usize) -> Point {
    Point::new(0.0, kick * (frame as f64 - at).max(0.0))
}

/// Tracking of such a throw.
fn followed(frames: usize, at: f64, kick: f64, link: f64, rng: &mut Noise) -> Vec<(usize, Mark)> {
    let off = linked_errors(frames, link, rng);
    let off = off.into_iter().enumerate();
    follow_errors(0..frames, 0, off.map(|(i, off)| off + hit(at, kick, i)))
}

/// The frames that the note names, if it names one stretch.
fn frames(analysis: &Analysis) -> Option<(usize, usize)> {
    let note = analysis.notes.iter().find(|n| n.starts_with(SUDDEN))?;
    let rest = note.strip_prefix(SUDDEN)?.strip_prefix(" in frames ")?;
    let (from, to) = rest.split_once(',')?.0.split_once(" to ")?;
    Some((from.parse().ok()?, to.parse().ok()?))
}

#[test]
fn a_hit_is_found_and_speeds_outside_the_named_frames_hold() {
    for link in [0.0, 0.45, 0.85] {
        for length in [16, 24, 48] {
            let mut rng = Noise::new(9_100);
            let mut outside = Coverage::default();
            let mut found = 0;
            for _ in 0..300 {
                let at = length as f64 / 2.0 + rng.uniform();
                let analysis = analyse(&project(followed(length, at, 6.0, link, &mut rng)));
                let Some((from, to)) = frames(&analysis) else {
                    continue;
                };
                found += usize::from((from as f64) < at && at < to as f64);
                for row in analysis
                    .rows
                    .iter()
                    .filter(|r| r.frame < from || r.frame > to)
                {
                    // Upwards, and the hit pushes down.
                    let kick = if row.frame as f64 > at {
                        6.0 * 60.0
                    } else {
                        0.0
                    };
                    let truth = 1275.0 - G * time(row.frame) - kick;
                    outside.add(analysis.value(row, Quantity::Vy).unwrap(), truth);
                }
            }
            println!("PASSMARK link {link}, {length} frames: {found} of 300 found");
            assert!(found >= 294, "{link} {length}: {found}");
            assert!(outside.share("speeds outside the named frames") >= 0.92);
        }
    }
}

#[test]
fn smooth_motion_is_seldom_called_sudden() {
    for link in [0.0, 0.45, 0.85] {
        for length in [16, 24, 48] {
            let mut rng = Noise::new(9_200);
            let named: usize = (0..500)
                .map(|_| {
                    let marks = follow_linked(0..length, 0, link, &mut rng);
                    count(&analyse(&project(marks)), SUDDEN)
                })
                .sum();
            println!("PASSMARK link {link}, {length} frames: {named} of 500 wrongly called sudden");
            // Two directions, each up to 3 %.
            assert!(named <= 35, "{link} {length}: {named}");
        }
    }
}

#[test]
fn few_followed_points_are_mentioned_but_few_clicks_are_not() {
    let mut rng = Noise::new(9_300);
    for (length, notes) in [(2, 0), (3, 1), (9, 1), (10, 0), (40, 0)] {
        let marks = follow_linked(0..length, 0, 0.0, &mut rng);
        assert_eq!(count(&analyse(&project(marks)), SHORT), notes, "{length}");
    }
    let by_hand = (0..8).map(|i| mark(3 * i, error(&mut rng, CLICK), CLICK, None));
    let by_hand: Vec<(usize, Mark)> = by_hand.collect();
    let analysis = analyse(&project(by_hand.clone()));
    assert_eq!(count(&analysis, SHORT) + count(&analysis, SUDDEN), 0);
    // A few followed from a click after those are still too few.
    let both = [by_hand, follow_linked(30..36, 0, 0.0, &mut rng)].concat();
    let notes = analyse(&project(both)).notes;
    let expected = "Only 6 points were followed from one click.";
    assert!(notes.iter().any(|n| n.starts_with(expected)), "{notes:?}");
}

#[test]
fn many_hits_are_counted_and_not_all_named() {
    let mut rng = Noise::new(9_400);
    // Bounces between two walls, every twelve frames.
    let bounce = |i: usize| 15.0 * ((i as f64 + 6.3).rem_euclid(24.0) - 12.0).abs();
    let off = linked_errors(72, 0.0, &mut rng).into_iter().enumerate();
    let off = off.map(|(i, off)| off + Point::new(bounce(i), 0.0));
    let notes = analyse(&project(follow_errors(0..72, 0, off))).notes;
    let sudden: Vec<&String> = notes.iter().filter(|n| n.starts_with(SUDDEN)).collect();
    assert_eq!(sudden.len(), 1, "{notes:?}");
    assert!(
        sudden[0].contains(" more places, so the speeds"),
        "{sudden:?}"
    );
}
