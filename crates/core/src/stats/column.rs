//! Columns worked out from other columns by a formula.

use super::{Answer, Note, Reading, StatsError, mix};
use crate::expr::Expr;

/// Pairs of these are tried, so files must not be able to ask for thousands.
pub const MOST_UNCERTAIN: usize = 40;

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
    let used = |k: &usize| formula.uses(*k);
    let sigmas: Vec<f64> = inputs.iter().map(Reading::sigma).collect();
    if let Some(bad) = (0..sigmas.len())
        .filter(used)
        .find(|k| !sigmas[*k].is_finite())
    {
        return Err(StatsError::BadUncertainty(bad + 1));
    }
    let around = Around {
        formula,
        value,
        uncertain: (0..sigmas.len())
            .filter(used)
            .filter(|k| sigmas[*k] > 0.0)
            .collect(),
        centre,
        sigmas,
    };
    if around.uncertain.len() > MOST_UNCERTAIN {
        return Err(StatsError::TooManyValues);
    }
    let mut slopes = formula.slopes(&around.centre);
    let bends = around.steepen_alone(&mut slopes);
    let twists = around.steepen_together(&mut slopes);
    let reading = mix(value, slopes.into_iter().zip(inputs));
    if !reading.sigma().is_finite() {
        return Err(StatsError::NoUncertainty);
    }
    Ok(Answer {
        reading,
        note: (bends || twists).then_some(Note::Rough),
    })
}

/// A formula and the surroundings its errors can take it to.
struct Around<'a> {
    formula: &'a Expr,
    centre: Vec<f64>,
    value: f64,
    sigmas: Vec<f64>,
    /// Which inputs have an error that the formula can feel.
    uncertain: Vec<usize>,
}

impl Around<'_> {
    /// How far the value moves when each of these inputs moves by its sigma.
    fn moved(&self, inputs: &[usize], sign: f64) -> f64 {
        let mut moved = self.centre.clone();
        for k in inputs {
            moved[*k] += sign * self.sigmas[*k];
        }
        self.formula.eval(&moved) - self.value
    }

    /// What may be missed before it matters: part of the whole uncertainty. And
    /// rounding in the last digits is not a bend.
    fn matters(&self, slopes: &[f64]) -> f64 {
        let moves = self
            .uncertain
            .iter()
            .map(|k| (slopes[*k] * self.sigmas[*k]).powi(2));
        let total = moves.filter(|m| m.is_finite()).sum::<f64>().sqrt();
        0.25 * total + 1e-12 * self.value.abs()
    }

    /// Replace slopes that understate how far each error alone can move the
    /// value, and say whether there were any.
    fn steepen_alone(&self, slopes: &mut [f64]) -> bool {
        let matters = self.matters(slopes);
        let mut rough = false;
        for k in self.uncertain.iter().copied() {
            let (up, down) = (self.moved(&[k], 1.0), self.moved(&[k], -1.0));
            let straight = (slopes[k] * self.sigmas[k]).abs();
            let reach = furthest(up, down);
            let broken = !(straight + up + down).is_finite();
            if broken || (up + down).abs() / 2.0 > matters || reach > straight + matters {
                rough = true;
                let least = if straight.is_finite() { straight } else { 0.0 };
                slopes[k] = reach.max(least).copysign(slopes[k]) / self.sigmas[k];
            }
        }
        rough
    }

    /// The same for errors that only matter together, as in a product of two
    /// numbers near zero.
    ///
    /// Each pair is tried by itself, since in `x*v - y*u` one can hide another.
    /// Larger groups are tried by moving one more input at a time.
    fn steepen_together(&self, slopes: &mut [f64]) -> bool {
        let matters = self.matters(slopes);
        let mut rough = false;
        // All of it goes to one input. Shared out, it could cancel again between
        // two that have an error in common.
        let mut add = |k: usize, extra: f64| {
            if extra > matters && extra.is_finite() {
                rough = true;
                slopes[k] = (slopes[k].abs() + extra / self.sigmas[k]).copysign(slopes[k]);
            }
        };
        let alone: Vec<f64> = self
            .uncertain
            .iter()
            .map(|k| self.moved(&[*k], 1.0))
            .collect();
        // What the inputs moved so far should do, going by singles and pairs.
        let mut foreseen = 0.0;
        let mut beyond = 0.0f64;
        for (i, k) in self.uncertain.iter().enumerate() {
            foreseen += alone[i];
            for (j, other) in self.uncertain[..i].iter().enumerate() {
                let extra = self.moved(&[*other, *k], 1.0) - alone[j] - alone[i];
                foreseen += extra;
                add(*other, extra.abs());
            }
            beyond = beyond.max((self.moved(&self.uncertain[..=i], 1.0) - foreseen).abs());
        }
        if let Some(first) = self.uncertain.first() {
            add(*first, beyond);
        }
        rough
    }
}

/// The larger of two moves. One where the formula has no value is ignored,
/// unless both are like that.
fn furthest(up: f64, down: f64) -> f64 {
    let moves = [up.abs(), down.abs()].into_iter();
    let real = moves.filter(|m| m.is_finite());
    real.reduce(f64::max).unwrap_or(f64::INFINITY)
}
