//! Columns worked out from other columns by a formula.

use super::{Answer, Note, Reading, StatsError, mix};
use crate::expr::Expr;

/// Work out a formula from readings, one for each name it was parsed with.
///
/// Uncertainties follow the formula's slopes. Where it bends too much for that,
/// as for `v^2` near `v = 0`, the largest change over one standard uncertainty
/// is used instead and the answer is marked [`Note::Rough`].
pub fn calculate(formula: &Expr, inputs: &[Reading]) -> Result<Answer, StatsError> {
    let centre: Vec<f64> = inputs.iter().map(|r| r.value).collect();
    let value = formula.eval(&centre);
    if !value.is_finite() {
        return Err(StatsError::NoValue);
    }
    let sigmas: Vec<f64> = inputs.iter().map(Reading::sigma).collect();
    let mut slopes = formula.slopes(&centre);
    let rough = steepen(formula, &centre, &sigmas, value, &mut slopes);
    Ok(Answer {
        reading: mix(value, slopes.into_iter().zip(inputs)),
        note: rough.then_some(Note::Rough),
    })
}

/// Replace slopes that understate how far the errors can move the value, and say
/// whether there were any.
fn steepen(formula: &Expr, centre: &[f64], sigmas: &[f64], value: f64, slopes: &mut [f64]) -> bool {
    /// Part of the whole uncertainty that may be missed before it matters.
    const MATTERS: f64 = 0.25;
    let uncertain: Vec<usize> = (0..centre.len())
        .filter(|k| sigmas[*k] > 0.0 && formula.uses(*k))
        .collect();
    let moved = |by: &[(usize, f64)]| {
        let mut inputs = centre.to_vec();
        for (k, sign) in by {
            inputs[*k] += sign * sigmas[*k];
        }
        formula.eval(&inputs) - value
    };
    let total = |slopes: &[f64]| {
        let moves = uncertain.iter().map(|k| (slopes[*k] * sigmas[*k]).powi(2));
        moves.filter(|m| m.is_finite()).sum::<f64>().sqrt()
    };
    // Rounding in the last digits is not a bend.
    let rounding = 1e-12 * value.abs();
    let matters = MATTERS * total(slopes) + rounding;
    let mut rough = false;
    let mut alone = 0.0;
    for k in uncertain.iter().copied() {
        let (up, down) = (moved(&[(k, 1.0)]), moved(&[(k, -1.0)]));
        alone += up;
        let straight = (slopes[k] * sigmas[k]).abs();
        let reach = furthest(up, down);
        let broken = !(straight + up + down).is_finite();
        if broken || (up + down).abs() / 2.0 > matters || reach > straight + matters {
            rough = true;
            let least = if straight.is_finite() { straight } else { 0.0 };
            slopes[k] = reach.max(least).copysign(slopes[k]) / sigmas[k];
        }
    }
    // In a product of two numbers near zero, neither matters without the other.
    let all: Vec<(usize, f64)> = uncertain.iter().map(|k| (*k, 1.0)).collect();
    let together = (moved(&all) - alone).abs();
    if together > MATTERS * total(slopes) + rounding {
        rough = true;
        for k in &uncertain {
            let extra = together / (sigmas[*k] * (uncertain.len() as f64).sqrt());
            slopes[*k] = (slopes[*k].abs() + extra).copysign(slopes[*k]);
        }
    }
    rough
}

/// The larger of two moves. One where the formula has no value is ignored,
/// unless both are like that.
fn furthest(up: f64, down: f64) -> f64 {
    let moves = [up.abs(), down.abs()].into_iter();
    let real = moves.filter(|m| m.is_finite());
    real.reduce(f64::max).unwrap_or(f64::INFINITY)
}
