//! Whether a curve through the height of a pendulum gives half its period.
//!
//! A pendulum is highest at both ends of its swing, so its height goes up and down twice
//! while it goes there and back once. A sine wave through the height finds that shorter
//! time, and looks right.

use super::{Analysis, data};
use crate::fit::{Fit, Model, fit_runs};
use crate::project::{Axis, FitChoice};
use std::f64::consts::TAU;

/// How far the sideways period may be from twice that of the height, as a part of it.
const NOT_TWICE: f64 = 0.03;
/// How far the height may be from greatest at the ends of the swing, as a part of its own
/// cycle. This sets a pendulum apart: a spring has no reason to keep such time.
const NOT_AT_THE_ENDS: f64 = 1.0 / 24.0;
/// The most that the height moves for each distance sideways. A swing of about 60 degrees
/// to each side reaches it, and a mass on a spring hardly ever sways so far.
const HIGHEST: f64 = 0.3;

impl Analysis {
    /// Whether this curve through the height gives half the period of a swing.
    ///
    /// If the camera is so far off level that the height shows more of the sideways motion
    /// than of its own, the curve finds the period of the swing itself, and this says no.
    ///
    /// A mass on a spring that also swings, once in every two bobs, can keep the same time by
    /// chance. It can be taken for a pendulum then, if it swings much further than it bobs.
    pub(super) fn is_half_a_swing(&self, choice: FitChoice, height: &Fit) -> bool {
        // Any other curve is spared the cost of a second one.
        let is_wave = matches!(choice.model, Model::Sine | Model::DampedSine);
        if !(is_wave && choice.axis == Axis::Y) {
            return false;
        }
        let across = FitChoice {
            axis: Axis::X,
            ..choice
        };
        let points = data(across, &self.runs(across));
        let Ok(sideways) = fit_runs(choice.model, &points, height.start) else {
            return false;
        };
        let Some((from, to)) = self.fitted_between(choice) else {
            return false;
        };
        let middle = (from + to) / 2.0;
        let [sideways, height] = [&sideways, height].map(|fit| Wave::at(fit, middle));
        // Sideways it is at an end a quarter of a turn on, where the height is also a
        // quarter of its own turn on.
        let late = height.turns - 0.25 - 2.0 * (sideways.turns - 0.25);
        to - from >= sideways.period
            && (sideways.period / (2.0 * height.period) - 1.0).abs() <= NOT_TWICE
            && (late - late.round()).abs() <= NOT_AT_THE_ENDS
            && height.size <= HIGHEST * sideways.size
    }
}

/// A sine wave at one time.
struct Wave {
    size: f64,
    period: f64,
    /// Turns since it last went up through its middle, and any number of whole ones.
    turns: f64,
}

impl Wave {
    /// `fit` is of a sine wave that may fade.
    fn at(fit: &Fit, time: f64) -> Self {
        let value = |k: usize| fit.parameters[k].value;
        let (t, period) = (time - fit.start, value(3));
        let faded = match fit.model {
            Model::DampedSine => (-t / value(4)).exp(),
            _ => 1.0,
        };
        Self {
            size: value(1) * faded,
            period,
            turns: t / period + value(2) / TAU,
        }
    }
}
