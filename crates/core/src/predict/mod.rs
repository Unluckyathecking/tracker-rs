//! How something should move by a person's own rule, to compare with how it did.
//!
//! The rule is two formulas, for x and y. With [`Law::Place`] they give the place at each
//! time. With [`Law::Acceleration`] or [`Law::Force`] they push the object along from a
//! place and a speed at the start, and the motion is worked out in small steps. A
//! [`Motion`] from formulas for the place is as exact as the formulas. One worked out in
//! steps is done twice, more finely the second time, and how far the two are apart is in
//! [`Motion::error`].
//!
//! Nothing here is a measurement, and nothing that measures or fits uses it.
//!
//! Formulas may come from files, so their length, the numbers in them and the work that
//! they can cause are limited.

mod apart;
mod ready;
mod steps;

pub use apart::{Along, Apart, Pair, Verdict, apart};
pub use ready::{About, Given, READY, Ready, Sort, round};

use crate::expr::{Expr, ExprError, unknown_names};
use crate::geom::Point;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use thiserror::Error;

/// More than anyone needs, and few enough that all fit in a list.
pub const MOST_NUMBERS: usize = 12;

/// Steps in working out formulas, for one motion. A slow laptop takes about a tenth of a
/// second for it.
const MOST_WORK: usize = 6_000_000;

/// A slope takes about as long as this many values.
const SLOPE: usize = 8;

/// What the formulas give. Projects keep these names, so they can never change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Law {
    /// The place, from the time alone.
    #[default]
    Place,
    Acceleration,
    /// The whole force, in newtons. The number `m` is the mass in kilograms.
    Force,
}

/// What a formula for a place can use, besides the start and its own numbers.
const TIME: [&str; 1] = ["t"];
/// And one for an acceleration or a force. `v` is the speed.
const MOVING: [&str; 6] = ["t", "x", "y", "vx", "vy", "v"];
/// The start, in the order of [`Start::values`].
pub const START: [&str; 5] = ["t0", "x0", "y0", "vx0", "vy0"];

pub const MASS: &str = "m";

/// Where and how fast it is when the model begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub time: f64,
    pub place: Point,
    pub velocity: Point,
}

impl Start {
    pub fn values(&self) -> [f64; 5] {
        let (p, v) = (self.place, self.velocity);
        [self.time, p.x, p.y, v.x, v.y]
    }
}

/// What is wrong with a formula.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{why}")]
pub struct Wrong {
    /// 0 for the formula along x and 1 for the one along y.
    pub formula: usize,
    /// The character to look at, if there is one.
    pub at: Option<usize>,
    pub why: String,
}

/// Two formulas, ready to be worked out.
#[derive(Clone, Debug)]
pub struct Model {
    law: Law,
    formulas: [Expr; 2],
    numbers: Vec<String>,
}

/// All that a model needs to run besides its formulas.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub start: Start,
    /// In the order of [`Model::numbers`].
    pub numbers: Vec<f64>,
    /// Metres in the unit of length, which turn newtons into that unit.
    pub metres: f64,
    /// About how far out a place may be, in the unit of length. The steps are chosen for it.
    pub precision: f64,
}

/// The motion at one time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub time: f64,
    pub place: Point,
    /// Missing where the place changes with a kink or a jump.
    pub velocity: Option<Point>,
    pub acceleration: Option<Point>,
}

/// Why a motion ends before it should, and when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stopped {
    /// The formulas have no value there, as for `1/0`, or too large a one.
    NoValue(f64),
    /// It changes so quickly that the steps would hardly get on.
    TooQuick(f64),
    /// There are too many times to work out for formulas this long.
    TooLong(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    /// For the times asked for, from the start on, as far as it got.
    pub moments: Vec<Moment>,
    /// How far out a place may be from working in steps, in the unit of length. Nothing
    /// for formulas of the place. A change that lasts for less than the time between two
    /// moments can be passed over, and this does not show it.
    pub error: Option<f64>,
    pub stopped: Option<Stopped>,
    /// How many steps in working out formulas it took.
    pub work: usize,
}

impl Law {
    fn variables(self) -> &'static [&'static str] {
        match self {
            Self::Place => &TIME,
            Self::Acceleration | Self::Force => &MOVING,
        }
    }

    /// Whether that is the name of something that the model works out by itself.
    fn gives(self, name: &str) -> bool {
        let names: &[&str] = match self {
            Self::Place => &["x", "y", "vx", "vy"],
            Self::Acceleration | Self::Force => &["ax", "ay"],
        };
        names.contains(&name)
    }

    /// Every name that a formula can use without its being a number to choose.
    pub fn names(self) -> Vec<&'static str> {
        [self.variables(), &START].concat()
    }
}

impl Model {
    /// Every name that means nothing yet becomes a number to choose. The mass is one for
    /// every [`Law::Force`].
    pub fn parse(law: Law, formulas: [&str; 2]) -> Result<Self, Wrong> {
        let known = law.names();
        let mut numbers: Vec<String> = Vec::new();
        if law == Law::Force {
            numbers.push(MASS.into());
        }
        let wrong = |formula: usize| {
            move |ExprError { at, message }| Wrong {
                formula,
                at: Some(at),
                why: message,
            }
        };
        for (formula, text) in formulas.into_iter().enumerate() {
            if let Some((at, name)) = words(text).find(|(_, word)| law.gives(word)) {
                return Err(Wrong {
                    formula,
                    at: Some(at),
                    why: not_here(law, name),
                });
            }
            for name in unknown_names(text, &known).map_err(wrong(formula))? {
                if !numbers.contains(&name) {
                    numbers.push(name);
                }
            }
            if numbers.len() > MOST_NUMBERS {
                return Err(Wrong {
                    formula,
                    at: None,
                    why: format!("A model can have at most {MOST_NUMBERS} numbers of its own."),
                });
            }
        }
        let mut names: Vec<&str> = known;
        names.extend(numbers.iter().map(String::as_str));
        let [x, y] = formulas;
        let formulas = [
            Expr::parse(x, &names).map_err(wrong(0))?,
            Expr::parse(y, &names).map_err(wrong(1))?,
        ];
        Ok(Self {
            law,
            formulas,
            numbers,
        })
    }

    /// The names of the numbers to choose, in the order they appear.
    pub fn numbers(&self) -> &[String] {
        &self.numbers
    }

    /// Which parts of [`START`] make a difference.
    pub fn uses(&self) -> [bool; 5] {
        let first = self.law.variables().len();
        [0, 1, 2, 3, 4].map(|k| {
            // Every model begins at a time, and is pushed along from a place and a speed.
            k == 0
                || self.law != Law::Place
                || self.formulas.iter().any(|formula| formula.uses(first + k))
        })
    }

    fn length(&self) -> usize {
        self.formulas.iter().map(Expr::length).sum::<usize>() + 8
    }

    /// The motion at these times, which must be in order. Those before the start are left
    /// out, as the model begins there.
    pub fn run(&self, case: &Case, times: &[f64]) -> Motion {
        let from = times.partition_point(|time| *time < case.start.time);
        let times = &times[from..];
        if case.numbers.len() != self.numbers.len() {
            return Motion {
                moments: Vec::new(),
                error: None,
                stopped: Some(Stopped::NoValue(case.start.time)),
                work: 0,
            };
        }
        match self.law {
            Law::Place => self.places(case, times),
            Law::Acceleration | Law::Force => steps::run(self, case, times),
        }
    }

    /// The values of the names of a [`Law::Place`], with the time to be filled in.
    fn fixed(&self, case: &Case) -> Vec<f64> {
        let mut values = vec![0.0; self.law.variables().len()];
        values.extend(case.start.values());
        values.extend(&case.numbers);
        values
    }

    fn places(&self, case: &Case, times: &[f64]) -> Motion {
        let mut values = self.fixed(case);
        let span = times.last().map_or(0.0, |last| last - case.start.time);
        let each = self.length() * (1 + 4 * SLOPE);
        let affordable = MOST_WORK / each;
        let mut moments = Vec::with_capacity(times.len());
        let mut stopped = None;
        for (k, &time) in times.iter().enumerate() {
            if k >= affordable {
                stopped = Some(Stopped::TooLong(time));
                break;
            }
            values[0] = time;
            let [x, y] = [0, 1].map(|k| self.formulas[k].eval(&values));
            let place = Point::new(x, y);
            if !is_sane(place) {
                stopped = Some(Stopped::NoValue(time));
                break;
            }
            let [vx, vy] = [0, 1].map(|k| self.slope(k, &mut values, time));
            let [ax, ay] = [0, 1].map(|k| self.bend(k, &mut values, time, 1e-4 * span));
            moments.push(Moment {
                time,
                place,
                velocity: both(vx, vy),
                acceleration: both(ax, ay),
            });
        }
        Motion {
            work: each * moments.len(),
            moments,
            error: None,
            stopped,
        }
    }

    /// How fast a formula changes with time, which is exact.
    fn slope(&self, formula: usize, values: &mut [f64], time: f64) -> Option<f64> {
        values[0] = time;
        let slope = self.formulas[formula].slopes(values)[0];
        slope.is_finite().then_some(slope)
    }

    /// How fast that changes, from the slopes a little before and after.
    fn bend(&self, formula: usize, values: &mut [f64], time: f64, by: f64) -> Option<f64> {
        let mut at = |steps: f64| self.slope(formula, values, time + steps * by);
        let bend = match (at(-1.0), at(1.0)) {
            (Some(before), Some(after)) => (after - before) / (2.0 * by),
            // As where a model with sqrt(t - t0) begins.
            _ => (4.0 * at(1.0)? - 3.0 * at(0.0)? - at(2.0)?) / (2.0 * by),
        };
        bend.is_finite().then_some(bend)
    }
}

/// The words of a formula and where each begins, counted in characters.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut at = 0;
    text.split(move |c| !is_word(c)).map(move |word| {
        let begins = at;
        at += word.chars().count() + 1;
        let name = without_number(word);
        (begins + word.chars().count() - name.chars().count(), name)
    })
}

/// `x` in `2x`, which multiplies the two, and in `2e3x`.
fn without_number(word: &str) -> &str {
    let digits = |text: &str| text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = &word[word.len() - digits(word)..];
    if rest.len() == word.len() {
        return word;
    }
    match rest.strip_prefix(['e', 'E']) {
        Some(power) if digits(power) < power.len() => &power[power.len() - digits(power)..],
        _ => rest,
    }
}

fn not_here(law: Law, name: &str) -> String {
    if law == Law::Place {
        format!(
            "A formula for the place can only use the time t, not {name}. For the place and \
             speed at the start use x0, y0, vx0 and vy0. If {name} has to be in it, give the \
             acceleration instead."
        )
    } else {
        format!(
            "{name} is what this works out, so it cannot be in it. Use t, x, y, vx, vy and v, \
             or another name for a number of your own."
        )
    }
}

fn both(x: Option<f64>, y: Option<f64>) -> Option<Point> {
    Some(Point::new(x?, y?))
}

/// Sizes that numbers can have here. What leaves them says nothing about anything on film.
const SIZES: RangeInclusive<f64> = -1e30..=1e30;

fn is_sane(place: Point) -> bool {
    SIZES.contains(&place.x) && SIZES.contains(&place.y)
}
