//! Fit standard curves to a position against time.

mod again;
mod assumed;
mod equations;
mod guess;
mod offset;
mod origin;
mod related;
mod solve;

use crate::geom::Measured;
pub(crate) use again::Curve;
use assumed::Assumed;
use equations::{Meeting, inverse};
use related::{Scatter, Spread};
use serde::{Deserialize, Serialize};
use solve::solve;
use std::f64::consts::TAU;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    Line,
    Parabola,
    Sine,
    DampedSine,
    Exponential,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Datum {
    pub time: f64,
    pub value: f64,
    pub sigma: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    pub model: Model,
    /// Where the curve's `t` counts from: the first point, unless asked otherwise.
    pub start: f64,
    /// In the order of [`Model::parameters`]. Uncertainties include the scatter
    /// of the points about the curve, and allow for neighbouring points whose errors
    /// go together.
    pub parameters: Vec<Measured>,
    /// Typical distance of a point from the curve, less its run's offset.
    pub rms: f64,
    /// How far each run lies above the curve, in the order given. None for the run
    /// that the curve goes through, the first with any points. An offset much larger
    /// than the error of a click means that something really moved, or that the
    /// curve is the wrong one.
    pub offsets: Vec<Option<Measured>>,
    /// What to know before trusting the result.
    pub doubts: Vec<Doubt>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doubt {
    /// Every place is about the same, so the numbers may be about something else than the
    /// object. [`Project::analyse`](crate::project::Project::analyse) finds this, not the fit.
    ///
    /// The words also hold for something that really is at rest, or that only turns.
    #[error(
        "This object hardly moved in the picture. Is the circle round the right thing? If it lay still at first, check that all points are on it."
    )]
    HardlyMoved,
    /// Something is wrong, and the parameters may mean little. Their uncertainties rest on
    /// the points scattering about the right curve, so here they can come out far too small
    /// or far too large, and [`Fit::value`] gives none.
    ///
    /// The limit is a miss of about six times the uncertainty of the points. A curve of the
    /// wrong shape that misses by a little less is not noticed, and its values still get a ±.
    #[error(
        "The curve misses the points by far more than their own uncertainty. It may be the wrong shape for this motion, so the uncertainties of its values are not known. Try another curve, or fit only part of the motion."
    )]
    Misses,
    /// Neighbouring points lie off the curve together, and there are too few of them to
    /// judge what that does to the uncertainties.
    #[error(
        "The uncertainty may be too small, because neighbouring points lie off the curve together. Long stretches on one side of the curve may mean it is the wrong shape. If you see that, try another curve."
    )]
    Linked,
    /// Usual for short clips, so this explains the uncertainties more than it warns.
    ///
    /// Having neither this nor [`Doubt::Linked`] doesn't prove an uncertainty right. In
    /// trials with 40 to 60 points, whose errors each kept half of the one before, 5 to 8 %
    /// of 95 % intervals were wrong with no doubt, for lines, parabolas and sines alike.
    /// Weak links that reach far are harder to notice: with the errors that tracking made
    /// in 40 frames of compressed video, 9 to 20 % were, in a separate trial of 192 made-up
    /// clips. [`Analysis::fit`](crate::analysis::Analysis::fit) allows for a strong link in
    /// all followed points, so its uncertainties don't depend on noticing one.
    ///
    /// It also leaves this out when every point was marked by hand. That rests on the errors
    /// of separate clicks being independent, which has not been checked on people clicking. With fewer than about 26 marks a
    /// curve that is slightly wrong then raises no doubt at all, such as a line through 15
    /// marks on a cart that slows from 200 to 185 pixels a second.
    #[error(
        "The uncertainty may be too small, because there are too few points to tell. Mark more points if you can. Long stretches on one side of the curve may mean it is the wrong shape. If you see that, try another curve."
    )]
    TooShort,
    /// The height of a pendulum gives half the period of its swing. The value and its
    /// uncertainty are right for the height. Only
    /// [`Analysis::fit`](crate::analysis::Analysis::fit) can tell, as it also has the sideways
    /// position.
    #[error(
        "For the period of the swing, plot the sideways position (x). The height goes up and down twice in each full swing, there and back, so this T is only half the period."
    )]
    TwiceEachSwing,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum FitError {
    #[error("This curve needs at least {0} points.")]
    TooFewPoints(usize),
    #[error(
        "There are too many points to look for a period in. Choose a part of the video with no \
         more than {0} of them."
    )]
    TooManyPoints(usize),
    #[error("Every point needs a time, a value and an uncertainty above zero.")]
    BadPoint,
    #[error("The points do not pin this curve down. Try a simpler one or more points.")]
    Undetermined,
}

/// The time to look for a period grows with the square of the number of points.
const MOST_FOR_A_PERIOD: usize = 20_000;

impl Model {
    pub const ALL: [Self; 5] = [
        Self::Line,
        Self::Parabola,
        Self::Sine,
        Self::DampedSine,
        Self::Exponential,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Parabola => "Parabola",
            Self::Sine => "Sine",
            Self::DampedSine => "Damped sine",
            Self::Exponential => "Exponential",
        }
    }

    pub fn equation(self) -> &'static str {
        match self {
            Self::Line => "x0 + v t",
            Self::Parabola => "x0 + v0 t + a t^2 / 2",
            Self::Sine => "c + A sin(2 pi t / T + p)",
            Self::DampedSine => "c + A exp(-t / tau) sin(2 pi t / T + p)",
            Self::Exponential => "c + A exp(-k t)",
        }
    }

    /// Name and power of length and time in each parameter's unit.
    pub fn parameters(self) -> &'static [(&'static str, i32, i32)] {
        match self {
            Self::Line => &[("x0", 1, 0), ("v", 1, -1)],
            Self::Parabola => &[("x0", 1, 0), ("v0", 1, -1), ("a", 1, -2)],
            Self::Sine => &[("c", 1, 0), ("A", 1, 0), ("p", 0, 0), ("T", 0, 1)],
            Self::DampedSine => &[
                ("c", 1, 0),
                ("A", 1, 0),
                ("p", 0, 0),
                ("T", 0, 1),
                ("tau", 0, 1),
            ],
            Self::Exponential => &[("c", 1, 0), ("A", 1, 0), ("k", 0, -1)],
        }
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

    /// Value of the curve for the parameters used inside the solver, which
    /// replace the period by angular frequency and the decay time by its rate.
    fn inner(self, p: &[f64], t: f64) -> f64 {
        match self {
            Self::Line => p[0] + p[1] * t,
            Self::Parabola => p[0] + p[1] * t + p[2] * t * t / 2.0,
            Self::Sine => p[0] + p[1] * (p[3] * t + p[2]).sin(),
            Self::DampedSine => p[0] + p[1] * (-p[4] * t).exp() * (p[3] * t + p[2]).sin(),
            Self::Exponential => p[0] + p[1] * (-p[2] * t).exp(),
        }
    }
}

impl Fit {
    pub fn at(&self, time: f64) -> f64 {
        let mut p: Vec<f64> = self.parameters.iter().map(|m| m.value).collect();
        if matches!(self.model, Model::Sine | Model::DampedSine) {
            p[3] = TAU / p[3];
        }
        if self.model == Model::DampedSine {
            p[4] = 1.0 / p[4];
        }
        self.model.inner(&p, time - self.start)
    }
}

/// What the errors of the points in a run have in common, whether or not it shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Together {
    /// How much of a point's error the next one is taken to keep.
    pub link: f64,
    /// One standard error of something that moves all the points at once, each by this much,
    /// in order of time. Empty if nothing does. The curve can take it for motion, so the
    /// scatter does not show it.
    pub drift: Vec<f64>,
}

/// Weighted least squares. The points may be in any order.
pub fn fit(model: Model, data: &[Datum]) -> Result<Fit, FitError> {
    fit_runs(model, &[data], earliest(&[data]))
}

/// As [`fit`], for points that come in runs, each followed from a click of its own.
/// The points of a run share the error of its click, so every run but the first may
/// lie a little off the curve, by an amount found along with it and given in
/// [`Fit::offsets`]. The curve's `t` counts from `start`.
pub fn fit_runs<R: AsRef<[Datum]>>(model: Model, runs: &[R], start: f64) -> Result<Fit, FitError> {
    let together = vec![Together::default(); runs.len()];
    fit_runs_from(model, runs, start, None, &together).map(|(fit, _)| fit)
}

/// As [`fit_runs`], for values that count from one of the points in the first run. The
/// first parameter is then uncertain by how the curve lies from that point, which has
/// a part in both. Also gives the curve to start from if the points move.
///
/// `together` has one for each run. The uncertainties are never less than for separate
/// errors.
pub(crate) fn fit_runs_from<R: AsRef<[Datum]>>(
    model: Model,
    runs: &[R],
    start: f64,
    zero: Option<usize>,
    together: &[Together],
) -> Result<(Fit, Curve), FitError> {
    let usable = |d: &Datum| (d.time + d.value + d.sigma).is_finite() && d.sigma > 0.0;
    if !runs.iter().flat_map(|run| run.as_ref()).all(usable) {
        return Err(FitError::BadPoint);
    }
    let count = model.parameters().len();
    // Counting from the first point keeps growing and turning terms well scaled.
    let first = earliest(runs);
    let all = from_first(runs, first);
    let reference = reference(&all);
    let (runs, together) = telling(&all, reference, together);
    let links: Vec<f64> = together.iter().map(|run| run.link).collect();
    let points: usize = runs.iter().map(|run| run.len()).sum();
    let unknown = count + runs.len().saturating_sub(1);
    if points <= unknown {
        return Err(FitError::TooFewPoints(unknown + 1));
    }
    if matches!(model, Model::Sine | Model::DampedSine) && points > MOST_FOR_A_PERIOD {
        return Err(FitError::TooManyPoints(MOST_FOR_A_PERIOD));
    }
    let best = solve(model, &runs)?;
    let curve = Curve {
        model,
        start,
        first,
        best: best.clone(),
    };
    let meeting = Meeting::new(model, &runs, &best);
    let cov = inverse(&meeting.normal()).ok_or(FitError::Undetermined)?;
    // The scatter about the curve sets the noise level, as for derivatives.
    let assumed = Assumed::new(&runs, &links, &meeting, &cov);
    let scatter = Scatter::new(&runs, &meeting, &cov, points - unknown, assumed, &together);
    let offsets = offset::offsets(model, &all, reference, &best, &scatter);
    let (best, change) = origin::moved(model, &best, first - start);
    let spread = |k| {
        let mut shares = scatter.shares(&change.row(k).transpose());
        if let (0, Some(zero)) = (k, zero) {
            shares[zero] -= runs[0][zero].sigma;
        }
        scatter.of(&shares)
    };
    let spreads: Vec<Spread> = (0..count).map(spread).collect();
    let mut parameters: Vec<Measured> = best
        .iter()
        .zip(&spreads)
        .map(|(value, spread)| Measured::new(*value, spread.sigma))
        .collect();
    tidy(model, &mut parameters);
    let known = |m: &Measured| m.value.is_finite() && m.sigma.is_finite();
    if !parameters.iter().chain(offsets.iter().flatten()).all(known) {
        return Err(FitError::Undetermined);
    }
    let fit = Fit {
        model,
        start,
        parameters,
        rms: rms(&runs, &meeting),
        offsets,
        doubts: doubts(&scatter, &spreads),
    };
    Ok((fit, curve))
}

/// The run that the curve goes through.
fn reference(all: &[Vec<Datum>]) -> usize {
    all.iter().position(|run| !run.is_empty()).unwrap_or(0)
}

/// The runs that say something about the curve. A later run of one point does not: its
/// own offset takes it to any. Each comes with what its errors have in common.
fn telling<'a>(
    all: &'a [Vec<Datum>],
    reference: usize,
    together: &'a [Together],
) -> (Vec<&'a [Datum]>, Vec<&'a Together>) {
    all.iter()
        .zip(together)
        .enumerate()
        .filter(|(k, (run, _))| *k == reference || run.len() > 1)
        .map(|(_, (run, together))| (run.as_slice(), together))
        .unzip()
}

/// Usual time between the points of a run.
fn median_step(runs: &[&[Datum]]) -> f64 {
    let steps = runs.iter().flat_map(|run| run.windows(2));
    let mut steps: Vec<f64> = steps.map(|p| p[1].time - p[0].time).collect();
    steps.sort_by(f64::total_cmp);
    let middle = steps.get(steps.len() / 2).copied().unwrap_or(0.0);
    middle.max(f64::MIN_POSITIVE)
}

fn doubts(scatter: &Scatter, spreads: &[Spread]) -> Vec<Doubt> {
    let linked = spreads.iter().any(|s| scatter.is_too_short_for(s));
    let all = [
        (scatter.misses_by_far(), Doubt::Misses),
        (linked, Doubt::Linked),
        (scatter.is_short() && !linked, Doubt::TooShort),
    ];
    all.into_iter()
        .filter(|(is_so, _)| *is_so)
        .map(|(_, doubt)| doubt)
        .collect()
}

/// Typical distance of a point from the curve, less its run's offset.
fn rms(runs: &[&[Datum]], meeting: &Meeting) -> f64 {
    let points = runs.iter().copied().flatten();
    let misses = points.zip(&meeting.misses).map(|(d, miss)| miss * d.sigma);
    let square: f64 = misses.map(|miss| miss * miss).sum();
    (square / meeting.misses.len() as f64).sqrt()
}

fn earliest<R: AsRef<[Datum]>>(runs: &[R]) -> f64 {
    let times = runs.iter().flat_map(|run| run.as_ref()).map(|d| d.time);
    times.fold(f64::INFINITY, f64::min)
}

/// Each run in order of time, counted from the first point of all.
fn from_first<R: AsRef<[Datum]>>(runs: &[R], first: f64) -> Vec<Vec<Datum>> {
    let shifted = |d: &Datum| Datum {
        time: d.time - first,
        ..*d
    };
    runs.iter()
        .map(|run| {
            let mut run: Vec<Datum> = run.as_ref().iter().map(shifted).collect();
            run.sort_by(|a, b| a.time.total_cmp(&b.time));
            run
        })
        .collect()
}

/// Turn rates into periods, and keep amplitude positive and phase in one turn.
fn tidy(model: Model, p: &mut [Measured]) {
    let invert = |m: Measured, top: f64| {
        Measured::new(top / m.value, (top * m.sigma / (m.value * m.value)).abs())
    };
    if matches!(model, Model::Sine | Model::DampedSine) {
        if p[1].value < 0.0 {
            p[1].value = -p[1].value;
            p[2].value += TAU / 2.0;
        }
        p[2].value = p[2].value.rem_euclid(TAU);
        p[3] = invert(p[3], TAU);
    }
    if model == Model::DampedSine {
        p[4] = invert(p[4], 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    fn data(n: usize, sigma: f64, rng: &mut Noise, f: impl Fn(f64) -> f64) -> Vec<Datum> {
        (0..n)
            .map(|i| {
                let time = (i as f64 + 0.3 * rng.uniform()) / 30.0;
                Datum {
                    time,
                    value: f(time) + sigma * rng.gaussian(),
                    sigma,
                }
            })
            .collect()
    }

    fn check(model: Model, truth: &[f64], n: usize) {
        // Late in a long video, where times are large.
        const LATE: f64 = 600.0;
        const RUNS: u32 = 400;
        let mut rng = Noise::new(3);
        let mut inside = vec![0u32; truth.len()];
        for _ in 0..RUNS {
            let mut p = truth.to_vec();
            if matches!(model, Model::Sine | Model::DampedSine) {
                p[3] = TAU / p[3];
            }
            if model == Model::DampedSine {
                p[4] = 1.0 / p[4];
            }
            let mut points = data(n, 0.0, &mut rng, |_| 0.0);
            let first = points[0].time;
            for d in &mut points {
                let t = d.time - first;
                d.time = LATE + t;
                d.value = model.inner(&p, t) + 0.002 * rng.gaussian();
                d.sigma = 0.002;
            }
            let found = fit(model, &points).unwrap();
            assert!(found.rms < 0.004, "{model:?} rms {}", found.rms);
            assert!((found.at(LATE + 0.5) - model.inner(&p, 0.5)).abs() < 0.004);
            for (k, (m, t)) in found.parameters.iter().zip(truth).enumerate() {
                inside[k] += u32::from((m.value - t).abs() < 1.96 * m.sigma);
            }
        }
        for (count, (name, ..)) in inside.iter().zip(model.parameters()) {
            let coverage = f64::from(*count) / f64::from(RUNS);
            println!(
                "PASSMARK coverage of {model:?} {name}: {:.1} %",
                100.0 * coverage
            );
            assert!(
                (0.90..=0.98).contains(&coverage),
                "{model:?} {name} {coverage}"
            );
        }
    }

    #[test]
    fn every_model_finds_its_parameters_with_honest_uncertainties() {
        check(Model::Line, &[0.2, 1.5], 30);
        check(Model::Parabola, &[0.2, 4.0, -9.81], 30);
        check(Model::Sine, &[0.1, 0.3, 1.0, 1.4], 90);
        check(Model::DampedSine, &[0.1, 0.3, 1.0, 0.8, 2.5], 120);
        check(Model::Exponential, &[1.0, -0.8, 2.0], 60);
    }

    #[test]
    fn half_a_swing_and_many_swings_are_both_found() {
        for (period, n) in [
            (2.5, 45),
            (0.25, 150),
            (0.8, 1800),
            (0.97, 1800),
            (0.51, 1800),
            // Many turns, each seen about five times.
            (0.16, 3600),
        ] {
            let mut rng = Noise::new(5);
            let points = data(n, 1e-4, &mut rng, |t| (TAU * t / period).sin());
            let found = fit(Model::Sine, &points).unwrap();
            assert!((found.parameters[3].value - period).abs() < 0.01 * period);
        }
    }

    #[test]
    fn a_long_gap_does_not_hide_the_period() {
        let mut rng = Noise::new(8);
        for (missing, period) in [(120, 0.987), (120, 0.71), (260, 1.13), (260, 0.64)] {
            let mut points = data(80 + missing, 1e-3, &mut rng, |t| (TAU * t / period).sin());
            points.drain(40..40 + missing);
            let found = fit(Model::Sine, &points).unwrap().parameters[3];
            assert!(
                (found.value - period).abs() < 0.001 * period,
                "{found:?} for {period}"
            );
        }
    }

    #[test]
    fn a_period_is_not_looked_for_in_too_many_points() {
        let mut rng = Noise::new(9);
        let points = data(MOST_FOR_A_PERIOD + 1, 1e-3, &mut rng, |t| t);
        for model in [Model::Sine, Model::DampedSine] {
            let refused = fit(model, &points).unwrap_err();
            assert_eq!(refused, FitError::TooManyPoints(MOST_FOR_A_PERIOD));
        }
        assert!(fit(Model::Line, &points).is_ok());
    }

    #[test]
    fn hopeless_data_is_refused() {
        let d = |time| Datum {
            time,
            value: 1.0,
            sigma: 1.0,
        };
        assert_eq!(
            fit(Model::Parabola, &[d(0.0); 3]),
            Err(FitError::TooFewPoints(4))
        );
        assert_eq!(fit(Model::Line, &[d(1.0); 5]), Err(FitError::Undetermined));
    }
}
