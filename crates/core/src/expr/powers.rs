//! What unit each number in a formula must have, from the units of its result and of one
//! name.

use super::Expr;
use super::steps::Op;

/// Powers of length and of time, such as 1 and -2 for m/s².
pub type Powers = [f64; 2];

/// Whether two powers, or shares of one, are the same but for rounding.
const NEAR: f64 = 1e-9;

/// The unit of what a step gives, as a sum over the unknown units.
#[derive(Clone)]
struct Unit {
    /// How often each unknown goes into it.
    of: Vec<f64>,
    and: Powers,
    /// What the step gives, if that is the same for any point.
    value: Option<f64>,
    /// Made of digits alone. Added to something, it is in the unit of that.
    is_plain: bool,
    /// The time itself, or that from another moment. A plain number taken from it is a time.
    is_time: bool,
    /// Whether nobody can tell the unit, as that of `1 + 2*t`: the 2 may be per second or not.
    is_lost: bool,
}

impl Unit {
    fn none(unknowns: usize) -> Self {
        Self {
            of: vec![0.0; unknowns],
            and: [0.0; 2],
            value: None,
            is_plain: false,
            is_time: false,
            is_lost: false,
        }
    }

    /// Whether something that is to be found has a part in it.
    fn has_unknowns(&self) -> bool {
        self.of.iter().any(|a| a.abs() > NEAR)
    }

    fn plus(&self, by: f64, other: &Self) -> Self {
        let sum = |a: &f64, b: &f64| a + by * b;
        Self {
            of: self
                .of
                .iter()
                .zip(&other.of)
                .map(|(a, b)| sum(a, b))
                .collect(),
            and: [0, 1].map(|k| sum(&self.and[k], &other.and[k])),
            value: None,
            is_plain: self.is_plain && other.is_plain,
            is_time: false,
            is_lost: self.is_lost || other.is_lost,
        }
    }

    fn times(self, by: f64) -> Self {
        Self {
            of: self.of.iter().map(|a| a * by).collect(),
            and: self.and.map(|a| a * by),
            is_time: false,
            ..self
        }
    }
}

/// Equations between units. Each holds if its unit comes out as none at all.
struct Rules {
    unknowns: usize,
    all: Vec<Unit>,
}

impl Rules {
    fn no_unit(&mut self, unit: Unit) {
        if !unit.is_plain && !unit.is_lost {
            self.all.push(unit);
        }
    }

    /// What two things that are added or compared have in common.
    fn same(&mut self, a: Unit, b: Unit) -> Unit {
        if a.is_lost || b.is_lost {
            let tells = |unit: &Unit| !unit.is_lost && unit.has_unknowns();
            let is_lost = !tells(&a) && !tells(&b);
            let one = if tells(&b) { b } else { a };
            return Unit {
                value: None,
                is_plain: false,
                is_lost,
                ..one
            };
        }
        let is_plain = a.is_plain && b.is_plain;
        if !a.is_plain && !b.is_plain {
            self.all.push(a.plus(-1.0, &b));
        }
        let one = if a.is_plain { b } else { a };
        Unit {
            value: None,
            is_plain,
            ..one
        }
    }

    /// A sum. A plain number beside something in a unit of time has a unit that nobody wrote
    /// down, or a number in the other part has one.
    fn sum(&mut self, a: Unit, b: Unit) -> Unit {
        let is_number = |unit: &Unit| unit.is_plain && unit.value != Some(0.0);
        let is_of_time = |unit: &Unit| {
            !unit.is_plain && !unit.has_unknowns() && unit.and.iter().any(|a| a.abs() > NEAR)
        };
        let is_unclear =
            is_number(&a) && is_of_time(&b) || is_number(&b) && is_of_time(&a) && !a.is_time;
        let sum = self.same(a, b);
        Unit {
            is_lost: sum.is_lost || is_unclear,
            ..sum
        }
    }

    /// The unknowns that these pin down, or None if they contradict each other.
    fn solve(self) -> Option<Vec<Option<Powers>>> {
        let mut rows = self.all;
        let mut found = vec![None; self.unknowns];
        let mut done = 0;
        let mut pivots = Vec::new();
        for k in 0..self.unknowns {
            let largest = (done..rows.len())
                .max_by(|a, b| rows[*a].of[k].abs().total_cmp(&rows[*b].of[k].abs()));
            let Some(row) = largest.filter(|row| rows[*row].of[k].abs() > NEAR) else {
                continue;
            };
            rows.swap(done, row);
            let by = rows[done].of[k];
            let pivot = rows[done].clone().times(by.recip());
            for (i, row) in rows.iter_mut().enumerate() {
                if i != done && row.of[k] != 0.0 {
                    *row = row.plus(-row.of[k], &pivot);
                }
            }
            rows[done] = pivot;
            pivots.push(k);
            done += 1;
        }
        if rows[done..]
            .iter()
            .any(|row| row.and.iter().any(|a| a.abs() > NEAR))
        {
            return None;
        }
        for (row, k) in rows.iter().zip(pivots) {
            let is_free = |(j, a): (usize, &f64)| j != k && a.abs() > NEAR;
            if !row.of.iter().enumerate().any(is_free) {
                found[k] = Some(row.and.map(|a| -a));
            }
        }
        Some(found)
    }
}

impl Expr {
    /// The unit of each name but the first, whose own is given, as is that of the result.
    /// None for one that could have any. `values` holds the numbers that are known, which
    /// tells what a power of them does.
    ///
    /// None as well where a plain number is added to a time, as for the A of `A*(1 + 2*t)`. Only
    /// `t - 0.5` is clear, as it can but be a time.
    ///
    /// None at all if there is no such set of units, as for `4.9*t^2` when that is a length:
    /// the 4.9 has a unit of its own there, which a formula doesn't say.
    pub fn powers(
        &self,
        first: Powers,
        values: &[Option<f64>],
        result: Powers,
    ) -> Option<Vec<Option<Powers>>> {
        // A power that isn't known gives something in a unit that isn't known either.
        let powers = self.steps.iter().filter(|op| matches!(op, Op::Power));
        let unknowns = self.names + powers.count();
        let mut next = self.names;
        let mut rules = Rules {
            unknowns,
            all: Vec::new(),
        };
        let none = Unit::none(unknowns);
        let one = |k: usize| {
            let mut unit = Unit::none(unknowns);
            unit.of[k] = 1.0;
            unit
        };
        let mut stack: Vec<Unit> = Vec::new();
        for step in &self.steps {
            let mut pop = || stack.pop().unwrap_or_else(|| Unit::none(unknowns));
            let unit = match *step {
                Op::Number(value) => Unit {
                    value: Some(value),
                    is_plain: true,
                    ..none.clone()
                },
                Op::Name(0) => Unit {
                    and: first,
                    is_time: true,
                    ..none.clone()
                },
                Op::Name(k) => Unit {
                    value: values.get(k).copied().flatten(),
                    ..one(k)
                },
                Op::Negate => {
                    let a = pop();
                    Unit {
                        value: a.value.map(|value| -value),
                        ..a
                    }
                }
                Op::Add | Op::Subtract | Op::Multiply | Op::Divide => {
                    let (b, a) = (pop(), pop());
                    let value = a.value.zip(b.value);
                    let (unit, value) = match step {
                        Op::Add => (rules.sum(a, b), value.map(|(a, b)| a + b)),
                        Op::Subtract => (rules.sum(a, b), value.map(|(a, b)| a - b)),
                        Op::Multiply => (a.plus(1.0, &b), value.map(|(a, b)| a * b)),
                        _ => (a.plus(-1.0, &b), value.map(|(a, b)| a / b)),
                    };
                    Unit { value, ..unit }
                }
                Op::Compare(_) => {
                    let (b, a) = (pop(), pop());
                    rules.same(a, b);
                    none.clone()
                }
                Op::Choose => {
                    let (no, yes, test) = (pop(), pop(), pop());
                    rules.no_unit(test);
                    rules.sum(yes, no)
                }
                Op::Power => {
                    let (power, base) = (pop(), pop());
                    let by = power.value.filter(|by| by.is_finite());
                    let value = base.value.zip(by).map(|(base, by)| base.powf(by));
                    rules.no_unit(power.clone());
                    next += 1;
                    match by {
                        _ if base.is_plain => Unit {
                            is_plain: power.is_plain,
                            value,
                            ..none.clone()
                        },
                        Some(by) => Unit {
                            value,
                            ..base.times(by)
                        },
                        None => one(next - 1),
                    }
                }
                Op::Call(function) => {
                    let a = pop();
                    match function.name {
                        "abs" => Unit { value: None, ..a },
                        "sqrt" => Unit {
                            value: None,
                            ..a.times(0.5)
                        },
                        _ => {
                            let is_plain = a.is_plain;
                            rules.no_unit(a);
                            Unit {
                                is_plain,
                                ..none.clone()
                            }
                        }
                    }
                }
            };
            stack.push(unit);
        }
        let is = Unit {
            and: result,
            ..none
        };
        rules.same(stack.pop()?, is);
        let mut found = rules.solve()?;
        found.truncate(self.names);
        Some(found.split_off(1))
    }
}
