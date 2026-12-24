//! The uncertainty that a speed has, for a gradient at the same place.

use super::{Reading, weights};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{Sample, State, differentiate, differentiate_followed};

/// What the points themselves show about a slope.
pub struct Slope {
    /// Scatter there, for a point that counts like most.
    scatter: f64,
    /// Uncertainty of the slope. It allows for errors that go together, and for bends that
    /// smoothing hides.
    whole: f64,
}

impl Slope {
    /// How many times larger the uncertainty is than `given`, which the readings' own
    /// uncertainties lead to, if separate errors of 1 would lead to `unit`. Places from
    /// tracking are given their scatter, and this then leads to exactly what their speed has.
    pub fn over(&self, given: f64, unit: f64) -> f64 {
        let alone = unit * self.scatter;
        let more = self.whole.powi(2) - alone.powi(2);
        if more < 0.0 {
            self.whole / alone
        } else if given > 0.0 {
            (1.0 + more / given.powi(2)).sqrt()
        } else {
            1.0
        }
    }
}

/// For readings that were not followed. None if the points can't show it.
pub fn of_separate(times: &[f64], readings: &[Reading], at: f64, window: usize) -> Option<Slope> {
    let samples = samples(times, readings);
    let states = differentiate(&samples, window);
    let after = states
        .partition_point(|s| s.time < at)
        .min(states.len() - 1);
    let from = if states[after].time > at {
        after.saturating_sub(1)
    } else {
        after
    };
    let weights = weights(readings);
    let scatter = (from..=after).map(|i| states[i].position.y.sigma * weights[i].sqrt());
    Some(Slope {
        scatter: scatter.fold(f64::INFINITY, f64::min),
        whole: between(&states, at)?.sigma,
    })
}

/// The speed itself, if these are all places that were followed. No window reaches from one
/// run into the next. None if a run is too short to have one.
pub fn of_followed(times: &[f64], readings: &[Reading], at: f64, window: usize) -> Option<Reading> {
    if readings.iter().any(|r| r.run.is_none()) {
        return None;
    }
    let samples = samples(times, readings);
    let mut runs: Vec<&[Sample]> = Vec::new();
    let mut from = 0;
    for run in readings.chunk_by(|a, b| a.run == b.run) {
        runs.push(&samples[from..from + run.len()]);
        from += run.len();
    }
    let found = between(&differentiate_followed(&runs, window).concat(), at)?;
    let nearest = times.partition_point(|t| *t < at).min(times.len() - 1);
    let run = readings[nearest].run?;
    Some(Reading {
        together: vec![(run, found.sigma)],
        ..Reading::exact(found.value)
    })
}

fn samples(times: &[f64], readings: &[Reading]) -> Vec<Sample> {
    let mut sigmas: Vec<f64> = readings.iter().map(Reading::sigma).collect();
    sigmas.sort_by(f64::total_cmp);
    let typical = sigmas[sigmas.len() / 2];
    // The scatter of the points sets the size, but no less than a tenth of this.
    let sample = |((time, reading), weight): ((&f64, &Reading), f64)| Sample {
        time: *time,
        position: Point::new(0.0, reading.value),
        cov: Cov2::round(typical / weight.sqrt()),
    };
    let points = times.iter().zip(readings).zip(weights(readings));
    points.map(sample).collect()
}

/// The speed at a point, or between two of them with the larger uncertainty.
fn between(states: &[State], at: f64) -> Option<Measured> {
    let after = states
        .partition_point(|s| s.time < at)
        .min(states.len() - 1);
    let speed = |i: usize| states[i].velocity.map(|v| v.y);
    let next = speed(after)?;
    if states[after].time <= at || after == 0 {
        return Some(next);
    }
    let last = speed(after - 1)?;
    let (from, to) = (states[after - 1].time, states[after].time);
    let part = (at - from) / (to - from);
    Some(Measured::new(
        last.value + part * (next.value - last.value),
        last.sigma.max(next.sigma),
    ))
}
