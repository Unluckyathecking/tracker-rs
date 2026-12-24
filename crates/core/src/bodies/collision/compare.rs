//! Whether a total is the same before and after, as far as can be told.

use crate::bodies::carry::Inputs;
use crate::bodies::steady::Model;
use crate::geom::{Measured, Point};
use serde::{Deserialize, Serialize};

/// What the measurements say. What it means for the experiment is for the
/// person who did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    /// The change is within its 95 % interval of nothing.
    Agree,
    /// The same, but the measurement could not have noticed if a fifth of what
    /// passed from one object to the other had gone missing.
    AgreeLoosely,
    /// The change is more than its 95 % interval. Chance alone does this about
    /// once in 20 times.
    Differ,
}

/// How a kinetic energy changed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    /// After take away before. Its uncertainty includes that of the scale, which
    /// no verdict does, because that cannot turn no change into one.
    pub change: Measured,
    /// The change in per cent of the total before. `None` if that total is too
    /// close to nothing for a percentage to mean much.
    pub percent: Option<Measured>,
}

const Z: f64 = 1.96;
/// An unseen change this large, beside what one object passed to the other, makes
/// agreement a weak statement.
const LOOSE: f64 = 0.2;

impl Verdict {
    /// A sentence about `what`, such as "Momentum".
    pub fn sentence(self, what: &str) -> String {
        match self {
            Self::Agree => format!("{what} before and after agree within their uncertainties."),
            Self::AgreeLoosely => format!(
                "{what} before and after agree within their uncertainties, but those are large enough to hide a real change."
            ),
            Self::Differ => {
                format!("{what} changed by more than the uncertainty in that change.")
            }
        }
    }

    fn new(agree: bool, unseen: f64, passed: f64) -> Self {
        match (agree, unseen < LOOSE * passed) {
            (false, _) => Self::Differ,
            (true, true) => Self::Agree,
            (true, false) => Self::AgreeLoosely,
        }
    }
}

/// Compare two totals of kinetic energy.
pub fn energies(
    model: &Model,
    before: impl Fn(&[f64]) -> f64,
    after: impl Fn(&[f64]) -> f64,
) -> Comparison {
    const CLEAR: f64 = 5.0;
    let inputs = &model.inputs;
    let start = inputs.carry(&before);
    Comparison {
        change: model.scaled(2, |x| after(x) - before(x)),
        percent: (start.value.abs() > CLEAR * start.sigma)
            .then(|| inputs.carry(|x| 100.0 * (after(x) / before(x) - 1.0))),
    }
}

/// Test a change in one number. `passed` is how much of it one object passed to
/// the other.
pub fn alone(inputs: &Inputs, change: impl Fn(&[f64]) -> f64, passed: f64) -> Verdict {
    let change = inputs.carry(change);
    let agree = change.value.abs() <= Z * change.sigma;
    Verdict::new(agree, change.value.abs() + Z * change.sigma, passed)
}

/// Test a change in both directions at once (Hotelling 1931).
pub fn together(inputs: &Inputs, change: impl Fn(&[f64]) -> Point, passed: f64) -> Verdict {
    let value = [
        inputs.carry(|x| change(x).x).value,
        inputs.carry(|x| change(x).y).value,
    ];
    let of = |a: f64, b: f64| inputs.spread(|x| a * change(x).x + b * change(x).y);
    let (x, y) = (of(1.0, 0.0), of(0.0, 1.0));
    // Work in units of each direction's own uncertainty.
    let (sx, sy) = (x.variance.sqrt(), y.variance.sqrt());
    let sum = of(1.0 / sx, 1.0 / sy);
    let linked = (sum.variance / 2.0 - 1.0).clamp(-0.999, 0.999);
    let (u, v) = (value[0] / sx, value[1] / sy);
    let distance = (u * u - 2.0 * linked * u * v + v * v) / (1.0 - linked * linked);
    let limit = limit(x.freedom.min(y.freedom));
    let most = (value[0].hypot(value[1])) + limit.sqrt() * sx.max(sy);
    Verdict::new(distance <= limit, most, passed)
}

/// Largest squared distance to expect 95 % of the time in two directions, when
/// the noise was judged from `freedom` spare points. For two directions the F
/// distribution has this simple form.
fn limit(freedom: f64) -> f64 {
    const RARE: f64 = 0.05;
    if freedom > 1e6 {
        return -2.0 * RARE.ln();
    }
    let n = freedom.max(2.0);
    n * (RARE.powf(-2.0 / (n - 1.0)) - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_joint_limit_matches_tables_of_f() {
        // T^2 = 2 n / (n - 1) F(2, n - 1) at 95 %.
        for (n, f) in [(3.0, 19.00), (6.0, 5.786), (11.0, 4.103), (61.0, 3.150)] {
            let expected = 2.0 * n / (n - 1.0) * f;
            assert!((limit(n) / expected - 1.0).abs() < 1e-3, "{}", limit(n));
        }
        assert!((limit(f64::INFINITY) - 5.991).abs() < 1e-3);
    }

    #[test]
    fn sentences_state_what_was_measured_and_no_more() {
        assert_eq!(
            Verdict::Agree.sentence("Momentum"),
            "Momentum before and after agree within their uncertainties."
        );
        let differ = Verdict::Differ.sentence("Kinetic energy");
        assert!(differ.contains("changed by more than the uncertainty in that change"));
        assert!(!differ.contains("lost") && !differ.contains("conserved"));
    }
}
