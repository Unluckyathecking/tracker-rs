//! The uncertainty that a speed has, for a gradient at the same place.

use super::{Reading, own_sigmas, weights};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{Sample, State, differentiate, differentiate_followed};
use std::collections::BTreeSet;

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
            // Only the scatter shrinks. What the readings share, such as the scale, stays.
            let shrunk = 1.0 + more / given.powi(2);
            shrunk.max((self.whole / alone).powi(2)).sqrt()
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
    let weights = weights(&own_sigmas(readings));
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
    let slope = |samples: &[Sample]| {
        let mut runs: Vec<&[Sample]> = Vec::new();
        let mut from = 0;
        for run in readings.chunk_by(|a, b| a.run == b.run) {
            runs.push(&samples[from..from + run.len()]);
            from += run.len();
        }
        between(&differentiate_followed(&runs, window).concat(), at)
    };
    // What a source does to the places, it does to their slope by the same sum.
    let moved = |source: usize| {
        let amounts: Vec<f64> = readings.iter().map(|r| r.amount(source)).collect();
        if is_zero_error(&amounts) {
            return Some((source, 0.0));
        }
        let moved = samples.iter().zip(amounts).map(|(sample, amount)| Sample {
            position: Point::new(0.0, amount),
            ..*sample
        });
        Some((source, slope(&moved.collect::<Vec<_>>())?.value))
    };
    let sources: BTreeSet<usize> = readings
        .iter()
        .flat_map(|r| r.errors.iter().map(|(source, _)| *source))
        .collect();
    let found = slope(&samples)?;
    let nearest = times.partition_point(|t| *t < at).min(times.len() - 1);
    Some(Reading {
        errors: sources.into_iter().map(moved).collect::<Option<_>>()?,
        ..Reading::linked(found.value, found.sigma, readings[nearest].run?)
    })
}

/// Whether a source moves all places alike, but for one at most. That one is the place that
/// they are measured from. Its error is part of the scatter, and must not count twice.
fn is_zero_error(amounts: &[f64]) -> bool {
    let mut sorted = amounts.to_vec();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted[sorted.len() / 2];
    amounts.iter().filter(|a| **a != usual).count() <= 1
}

fn samples(times: &[f64], readings: &[Reading]) -> Vec<Sample> {
    let mut sigmas = own_sigmas(readings);
    let weights = weights(&sigmas);
    sigmas.sort_by(f64::total_cmp);
    let typical = sigmas[sigmas.len() / 2];
    // The scatter of the points sets the size, but no less than a tenth of this.
    let sample = |((time, reading), weight): ((&f64, &Reading), f64)| Sample {
        time: *time,
        position: Point::new(0.0, reading.value),
        cov: Cov2::round(typical / weight.sqrt()),
    };
    times
        .iter()
        .zip(readings)
        .zip(weights)
        .map(sample)
        .collect()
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
