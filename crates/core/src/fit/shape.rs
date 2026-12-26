//! What each curve says about itself, in a file of its own. `line.rs` is the shortest.

use super::{Datum, Model};
use crate::geom::Measured;
use nalgebra::{DMatrix, DVector};

/// All that the program knows about one curve.
///
/// The solver may work with another form of a parameter than the one shown, such as a rate
/// in place of a period. `value`, `start` and `moved` take the solver's form.
pub(super) struct Shape {
    /// As in reports. The command line takes it in small letters, with hyphens for spaces.
    pub name: &'static str,
    /// In plain letters. A parameter called `x0` is told as `y0` for a height.
    pub equation: &'static str,
    /// Name and power of length and time in each parameter's unit. The first must lift the
    /// whole curve, because the error of a click goes into it.
    pub parameters: &'static [(&'static str, i32, i32)],
    pub words: Words,
    /// The value at a time. The slopes along each parameter are worked out from it.
    pub value: fn(&[f64], f64) -> f64,
    /// Where the solver starts, from points in order of time, the first at zero, and the
    /// time of the last.
    pub start: fn(&[Datum], f64) -> Option<DVector<f64>>,
    /// The parameters if time counts from so many seconds earlier, and how each new one
    /// (row) changes with each old one (column). Both start out as if nothing changed.
    pub moved: fn(&DVector<f64>, f64, &mut DVector<f64>, &mut DMatrix<f64>),
    pub forms: Forms,
    /// For a curve whose `start` takes too long with more points.
    pub most_points: Option<usize>,
    pub sample: Sample,
}

/// How the window tells about a curve.
#[derive(Clone, Copy, Debug)]
pub struct Words {
    pub name: &'static str,
    /// When to use it.
    pub hint: &'static str,
    /// As [`Model::equation`], with proper signs.
    pub equation: &'static str,
    /// One for each of [`Model::parameters`]. Say "at t = 0:" of one that depends on where
    /// time counts from, as zero need not be where the fitted part starts.
    pub parameters: &'static [&'static str],
    /// The place of the parameter that most people fit this curve for.
    pub main: usize,
}

/// A motion with this shape, for tests that try every curve.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// As shown, in metres and seconds. None may be zero.
    pub parameters: &'static [f64],
    /// How many points, thirty a second, settle all of them well.
    pub points: usize,
}

/// How to go between the parameters as shown and as the solver has them.
pub(super) struct Forms {
    pub to_solver: fn(&mut [f64]),
    pub to_shown: fn(&mut [Measured]),
}

/// For a curve whose parameters are shown as the solver has them.
pub(super) const SAME: Forms = Forms {
    to_solver: |_| {},
    to_shown: |_| {},
};

impl Model {
    pub fn name(self) -> &'static str {
        self.shape().name
    }

    pub fn equation(self) -> &'static str {
        self.shape().equation
    }

    /// Name and power of length and time in each parameter's unit.
    pub fn parameters(self) -> &'static [(&'static str, i32, i32)] {
        self.shape().parameters
    }

    pub fn words(self) -> &'static Words {
        &self.shape().words
    }

    pub fn sample(self) -> Sample {
        self.shape().sample
    }

    /// The curve's value at `t`, for parameters in the order of [`Model::parameters`].
    pub fn at(self, parameters: &[f64], t: f64) -> f64 {
        let mut p = parameters.to_vec();
        (self.shape().forms.to_solver)(&mut p);
        self.inner(&p, t)
    }

    /// The right-hand side for something with a symbol of its own: a height `y` starts
    /// at `y0`.
    pub fn equation_for(self, symbol: &str) -> String {
        self.starting(symbol, self.equation())
    }

    /// As [`Model::parameters`], named as in [`Model::equation_for`].
    pub fn parameters_for(self, symbol: &str) -> Vec<(String, i32, i32)> {
        let parameters = self.parameters().iter();
        parameters
            .map(|&(name, up, across)| (self.starting(symbol, name), up, across))
            .collect()
    }

    /// `x0` stays where the new name would stand for two things, or for nothing.
    fn starting(self, symbol: &str, text: &str) -> String {
        let name = format!("{symbol}0");
        let taken = |p: &(&str, i32, i32)| p.0 == name || p.0 == symbol;
        let taken = self.parameters().iter().any(taken);
        let is_symbol = !symbol.is_empty() && symbol.chars().all(char::is_alphanumeric);
        match is_symbol && !taken {
            true => text.replace("x0", &name),
            false => text.to_owned(),
        }
    }

    /// Value of the curve for the parameters used inside the solver.
    pub(super) fn inner(self, p: &[f64], t: f64) -> f64 {
        (self.shape().value)(p, t)
    }
}
