//! How much larger the real scatter of a track is than the stated uncertainties.
//!
//! It is judged from what quadratics through five neighbouring points leave over. No
//! smooth curve fits where the motion changes at once, as when something is let go or
//! hit, so windows across such a change say nothing about the scatter. An object may
//! also be harder to follow after the change, so each side of it is judged on its own.

use super::{Datum, median, nearest_range, quadratic};
use crate::geom::small_sample_widening_between;
use std::ops::Range;

/// Noise is judged from this many neighbours whatever the smoothing, so that the
/// misfit of a wide window is not mistaken for noise.
const WINDOW: usize = 5;
/// Coefficients of a quadratic.
const COEFFICIENTS: usize = 3;
/// Points on each side of a possible change that show how well a smooth curve fits.
const SIDE: usize = 6;
/// Fewer than this many leave too little to go by. All of them can be on the wrong side.
const LEAST_SIDE: usize = 5;
/// Points that may lie within the change, as when a hand slows a ball.
const LONGEST_CHANGE: usize = 2;
/// How rarely chance alone may make a window look like a change.
const BY_CHANCE: f64 = 1e-3;
/// No track is free of error, even one that never moves.
const LEAST: f64 = 0.1;

/// How many times larger errors with such a link are than what they leave about a quadratic
/// through [`WINDOW`] points shows.
pub(super) fn hidden_by(link: f64) -> f64 {
    // The two shapes that no quadratic can take up, and their squares.
    const LEFT: [([f64; WINDOW], f64); 2] = [
        ([-1.0, 2.0, 0.0, -2.0, 1.0], 10.0),
        ([1.0, -4.0, 6.0, -4.0, 1.0], 70.0),
    ];
    let shown = LEFT.iter().map(|(shape, square)| {
        let along = |i: usize| (0..WINDOW).map(move |j| (i, j));
        let pairs = (0..WINDOW).flat_map(along);
        let shown = pairs.map(|(i, j)| shape[i] * shape[j] * link.powi(i.abs_diff(j) as i32));
        shown.sum::<f64>() / square
    });
    (shown.sum::<f64>() / LEFT.len() as f64).sqrt().recip()
}

/// Neighbouring windows with no change among them.
struct Piece {
    points: Range<usize>,
    chi2: f64,
    freedom: f64,
    /// Spare points these windows are worth.
    spare: f64,
}

/// The real scatter over the stated uncertainty, for each point of each run. With no
/// run of [`WINDOW`] points there is nothing to judge by, and it is 1.
pub(super) fn levels(runs: &[Vec<Datum>]) -> Vec<Vec<f64>> {
    let longest = longest(runs);
    let pieces: Vec<Vec<Piece>> = runs.iter().map(|run| cut(run, longest)).collect();
    // Only a change inside a run starts a new part: a new click changes nothing real.
    let mut parts: Vec<Vec<&Piece>> = vec![Vec::new()];
    for run in &pieces {
        for (i, piece) in run.iter().enumerate() {
            if i > 0 {
                parts.push(Vec::new());
            }
            parts.last_mut().expect("starts with one").push(piece);
        }
    }
    let judged: Vec<Option<f64>> = parts.iter().map(|part| level(part)).collect();
    let largest = judged.iter().flatten().copied().reduce(f64::max);
    let found: Vec<f64> = judged
        .into_iter()
        .map(|level| level.or(largest).unwrap_or(1.0))
        .collect();
    let mut part = 0;
    runs.iter()
        .zip(&pieces)
        .map(|(run, pieces)| {
            let first = part;
            part += pieces.len().saturating_sub(1);
            spread_out(run.len(), pieces, &found[first..=part])
        })
        .collect()
}

/// Where each run changes at once: the points beside it, or within it if it lasts.
pub(super) fn sudden_changes(runs: &[Vec<Datum>]) -> Vec<Vec<Range<usize>>> {
    let longest = longest(runs);
    let places = |run: &Vec<Datum>| {
        let (_, changed) = windows(run, longest);
        let mut next = 0;
        let place = |alike: &[bool]| {
            let first = next;
            next += alike.len();
            // Every one of these windows holds the change.
            let (last, end) = (next - 1, first + WINDOW - 1);
            alike[0].then(|| last.min(end)..last.max(end) + 1)
        };
        changed.chunk_by(|a, b| a == b).filter_map(place).collect()
    };
    runs.iter().map(places).collect()
}

/// A window that lasts longer than this holds a gap.
fn longest(runs: &[Vec<Datum>]) -> f64 {
    let spans = runs
        .iter()
        .filter(|run| run.len() >= WINDOW)
        .flat_map(|run| (0..run.len()).map(|i| span(&run[nearest_range(run, i, WINDOW)])));
    2.0 * median(spans.collect())
}

fn span(points: &[Datum]) -> f64 {
    points[points.len() - 1].time - points[0].time
}

/// The level of windows that belong together, if there are any.
fn level(part: &[&Piece]) -> Option<f64> {
    let total = |of: fn(&Piece) -> f64| part.iter().map(|piece| of(piece)).sum::<f64>();
    let freedom = total(|p| p.freedom);
    let level = (total(|p| p.chi2) / freedom).sqrt().max(LEAST);
    (freedom > 0.0).then(|| level * small_sample_widening_between(total(|p| p.spare)))
}

/// Gives each point the level of the piece it is in. One within a change takes the
/// larger of its neighbours'.
fn spread_out(length: usize, pieces: &[Piece], levels: &[f64]) -> Vec<f64> {
    let at = |i: usize| {
        let after = pieces.partition_point(|piece| piece.points.end <= i);
        let holds = pieces[after..].iter().take_while(|p| p.points.start <= i);
        match holds.count() {
            0 => after.saturating_sub(1)..(after + 1).min(levels.len()),
            count => after..after + count,
        }
    };
    (0..length)
        .map(|i| levels[at(i)].iter().copied().fold(0.0, f64::max))
        .collect()
}

/// The misfit of each window of a run, and whether the motion changes in it. Those that
/// last longer than `longest` hold a gap, and a misfit across one is not noise.
fn windows(run: &[Datum], longest: f64) -> (Vec<Option<f64>>, Vec<bool>) {
    let misfits: Vec<Option<f64>> = run
        .windows(WINDOW)
        .map(|w| (span(w) <= longest).then(|| misfit(w)).flatten())
        .collect();
    let changed = changes(run, &misfits);
    (misfits, changed)
}

/// The windows of a run, cut where the motion changes.
fn cut(run: &[Datum], longest: f64) -> Vec<Piece> {
    let (misfits, changed) = windows(run, longest);
    let mut windows = vec![0..0; 0];
    for first in (0..misfits.len()).filter(|first| !changed[*first]) {
        match windows.last_mut() {
            Some(Range { end, .. }) if *end == first => *end += 1,
            _ => windows.push(first..first + 1),
        }
    }
    // Overlapping windows are fine for an average.
    let nearest: Vec<usize> = (0..run.len())
        .map(|i| nearest_range(run, i, WINDOW).start)
        .collect();
    let below = |first: usize| nearest.partition_point(|near| *near < first);
    let mut pieces: Vec<Piece> = windows
        .into_iter()
        .map(|windows| {
            let inside = &nearest[below(windows.start)..below(windows.end)];
            let used = || inside.iter().filter_map(|first| misfits[*first]);
            Piece {
                points: windows.start..windows.end + WINDOW - 1,
                chi2: used().sum(),
                freedom: used().count() as f64 * (WINDOW - COEFFICIENTS) as f64,
                spare: spare_points(&misfits[windows]),
            }
        })
        .collect();
    // Points with only gaps about them go with their neighbours.
    if pieces.iter().any(|piece| piece.freedom > 0.0) {
        pieces.retain(|piece| piece.freedom > 0.0);
    }
    pieces
}

/// Sum of squares about a quadratic.
fn misfit(points: &[Datum]) -> Option<f64> {
    Some(quadratic(points, points[0].time)?.chi2)
}

/// Which windows reach across a change. They fit far worse than the points just before
/// it and just after it do, each by themselves.
fn changes(run: &[Datum], misfits: &[Option<f64>]) -> Vec<bool> {
    let n = run.len();
    let side = |points: Range<usize>| -> Option<(f64, f64)> {
        if points.len() < LEAST_SIDE {
            return None;
        }
        let spare = (points.len() - COEFFICIENTS) as f64;
        // A curve through a perfect track leaves only rounding.
        let least = spare * LEAST * LEAST;
        Some((misfit(&run[points])?.max(least), spare))
    };
    let before: Vec<_> = (0..=n).map(|b| side(b.saturating_sub(SIDE)..b)).collect();
    let after: Vec<_> = (0..=n).map(|a| side(a..n.min(a + SIDE))).collect();
    let mut changed = vec![false; misfits.len()];
    for within in 0..=LONGEST_CHANGE {
        let sides = before.iter().zip(after.iter().skip(within));
        for (start, sides) in sides.enumerate() {
            let (Some((left, l)), Some((right, r))) = sides else {
                continue;
            };
            let (left, l, right, r) = (*left, *l, *right, *r);
            let end = start + within;
            // Points beside a long change can belong to it, so both sides must be full.
            if within > 0 && l.min(r) < (SIDE - COEFFICIENTS) as f64 {
                continue;
            }
            // One side can be much rougher than the other.
            let spare = l + r;
            let usual = (left + right).max(spare * (left / l).max(right / r));
            let limit = usual * (BY_CHANCE.powf(-2.0 / spare) - 1.0);
            for first in start + 1 - WINDOW..end.min(misfits.len()) {
                changed[first] |= misfits[first].is_some_and(|chi2| chi2 > limit);
            }
        }
    }
    // With nothing left to go by, it is safer to take the misfit for noise.
    if (0..misfits.len()).all(|i| changed[i] || misfits[i].is_none()) {
        changed.fill(false);
    }
    changed
}

/// How many spare points the windows that are used are worth. By the rule of
/// Satterthwaite (1946), windows that overlap are worth 2 for the first, and 4/7 for
/// each one after.
fn spare_points(misfits: &[Option<f64>]) -> f64 {
    misfits
        .split(Option::is_none)
        .filter(|stretch| !stretch.is_empty())
        .map(|stretch| 2.0 + (stretch.len() - 1) as f64 * 4.0 / 7.0)
        .sum()
}
