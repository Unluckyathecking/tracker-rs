//! Where to begin looking for the parameters that nobody gave a starting value.
//!
//! A search only finds the best answer near its start, and a wave has a wrong one for each
//! swing more or less. So try many, spread over what makes sense for the unit of each
//! number, and go on from those that lie nearest to the points. Numbers that the curve
//! simply goes up with, such as the `A` and `c` of `A*exp(-k*t) + c`, need no trying: the
//! best ones follow at once from the others.

use super::work::Job;
use crate::expr::Powers;
use crate::fit::Datum;
use nalgebra::{DMatrix, DVector, SVD};
use std::f64::consts::PI;

/// How many to try. Each costs about as much as a step of the search.
const MOST: usize = 1500;

/// How many of them to go on from.
const KEPT: usize = 12;

/// How large times and values are here.
struct Sizes {
    first: f64,
    last: f64,
    /// Usual time from one point to the next.
    step: f64,
    value: f64,
}

/// Starting values, the most promising first. There is always at least one.
pub fn find(job: &mut Job, kinds: &[Option<Powers>], given: &[Option<f64>]) -> Vec<DVector<f64>> {
    let count = given.len();
    let ones = DVector::from_fn(count, |k, _| given[k].unwrap_or(1.0));
    if given.iter().all(Option::is_some) {
        return vec![ones];
    }
    let sizes = Sizes::of(job.data);
    // Those that `is_tried` are spread out evenly, and the others are anywhere.
    let at = |i: usize, is_tried: &[bool]| {
        let tried = is_tried.iter().filter(|is| **is).count().max(1);
        let mut next = 0;
        let mut value = |k: usize| {
            let place = if is_tried[k] { next } else { 0 };
            next += usize::from(is_tried[k]);
            given[k].unwrap_or_else(|| guess(kinds[k], &sizes, spread(i, place, tried)))
        };
        DVector::from_fn(count, |k, _| value(k))
    };
    let unknown: Vec<bool> = given.iter().map(Option::is_none).collect();
    let simple = simple(job, given, &|i| at(i, &unknown));
    let is_tried: Vec<bool> = unknown.iter().zip(&simple).map(|(a, b)| *a && !b).collect();
    let most = if is_tried.contains(&true) { MOST } else { 1 };
    let mut found: Vec<(f64, DVector<f64>)> = Vec::new();
    for i in 0..most {
        if job.part_done() > 0.2 || !job.may_go_on() {
            break;
        }
        let try_here = if i == 0 {
            ones.clone()
        } else {
            at(i, &is_tried)
        };
        let Some((chi2, best)) = with_best(job, try_here, &simple) else {
            continue;
        };
        if found.len() < KEPT || found.last().is_some_and(|(worst, _)| chi2 < *worst) {
            let place = found.partition_point(|(other, _)| *other <= chi2);
            found.insert(place, (chi2, best));
            found.truncate(KEPT);
        }
    }
    let mut found: Vec<DVector<f64>> = found.into_iter().map(|(_, at)| at).collect();
    if found.is_empty() {
        found.push(ones);
    }
    found
}

impl Sizes {
    fn of(data: &[Datum]) -> Self {
        let range = |of: fn(&Datum) -> f64| {
            let values = || data.iter().map(of);
            let low = values().fold(f64::INFINITY, f64::min);
            (low, values().fold(f64::NEG_INFINITY, f64::max))
        };
        let (first, last) = range(|d| d.time);
        let (low, high) = range(|d| d.value);
        let or_one = |size: f64| if size > 0.0 { size } else { 1.0 };
        Self {
            first,
            last,
            step: or_one((last - first) / data.len() as f64),
            value: or_one(high - low),
        }
    }
}

/// The part from 0 to 1 at which the `i`-th try has its `k`-th number of `count`. They fill
/// the space evenly (Roberts 2018), and are the same each time, so that a fit is too.
fn spread(i: usize, k: usize, count: usize) -> f64 {
    // Steps are powers of one over the root of x^(count + 1) = x + 1.
    let mut root = 1.5f64;
    for _ in 0..40 {
        root = (root + 1.0).powf((count as f64 + 1.0).recip());
    }
    (0.5 + i as f64 * root.powi(-(k as i32 + 1))).fract()
}

/// Something that a number of this kind could well be.
fn guess(kind: Option<Powers>, sizes: &Sizes, part: f64) -> f64 {
    let between = |low: f64, high: f64, part: f64| low * (high / low).powf(part);
    let length = sizes.last - sizes.first;
    // Halves of the range for each sign.
    let signed = |low: f64, high: f64| {
        let sign = if part < 0.5 { 1.0 } else { -1.0 };
        sign * between(low, high, (2.0 * part).fract())
    };
    match kind {
        // An angle or a power.
        Some([0.0, 0.0]) => PI * (2.0 * part - 1.0),
        // How fast something turns or fades. No wave can be told that is faster than one
        // swing in two points.
        Some([0.0, -1.0]) if part < 0.9 => between(0.1 / length, PI / sizes.step, part / 0.9),
        Some([0.0, -1.0]) => -between(0.1 / length, 10.0 / length, 10.0 * part - 9.0),
        // A moment, or how long something takes.
        Some([0.0, 1.0]) if part < 0.4 => sizes.first + length * part / 0.4,
        Some([0.0, 1.0]) => between(2.0 * sizes.step, 10.0 * length, (part - 0.4) / 0.6),
        Some([lengths, times]) => {
            let size = sizes.value.powf(lengths) * length.powf(times);
            signed(0.03 * size, 30.0 * size)
        }
        None => signed(0.01, 300.0),
    }
}

/// Which of the numbers that nobody gave the curve goes up with evenly, whatever the others
/// of them are.
fn simple(job: &Job, given: &[Option<f64>], at: &dyn Fn(usize) -> DVector<f64>) -> Vec<bool> {
    const TRIED: usize = 40;
    const NEEDED: usize = 3;
    let few = job.data.len().div_ceil(20);
    let times: Vec<f64> = job.data.iter().step_by(few).map(|d| d.time).collect();
    let slopes = |at: &DVector<f64>| -> Option<Vec<Vec<f64>>> {
        let slopes = times.iter().map(|t| job.curve.slopes(at.as_slice(), *t));
        let slopes: Vec<Vec<f64>> = slopes.collect();
        let is_known = slopes.iter().flatten().all(|slope| slope.is_finite());
        is_known.then_some(slopes)
    };
    let mut simple = vec![false; given.len()];
    for k in (0..given.len()).filter(|k| given[*k].is_none()) {
        simple[k] = true;
        let mut seen = 0;
        for i in 1..=TRIED {
            let here = at(i);
            let mut there = here.clone();
            for j in (0..given.len()).filter(|j| simple[*j]) {
                there[j] = here[j] * (1.7 + j as f64 / 7.0) + 0.3;
            }
            let (Some(a), Some(b)) = (slopes(&here), slopes(&there)) else {
                continue;
            };
            let is_even = (0..given.len()).filter(|j| simple[*j]).all(|j| {
                let sizes = a.iter().chain(&b).map(|row| row[j].abs());
                let size = sizes.fold(0.0, f64::max);
                a.iter()
                    .zip(&b)
                    .all(|(a, b)| (a[j] - b[j]).abs() <= 1e-9 * size)
            });
            if !is_even {
                simple[k] = false;
                break;
            }
            seen += 1;
            if seen == NEEDED {
                break;
            }
        }
        simple[k] &= seen > 0;
    }
    simple
}

/// These numbers with the best ones for all that are simple, and how far the curve then
/// lies from the points. None if it has no value at some of them.
fn with_best(job: &mut Job, mut at: DVector<f64>, simple: &[bool]) -> Option<(f64, DVector<f64>)> {
    let columns: Vec<usize> = (0..simple.len()).filter(|k| simple[*k]).collect();
    let misses = job.misses(&at);
    if columns.is_empty() {
        let chi2 = misses.norm_squared();
        return chi2.is_finite().then_some((chi2, at));
    }
    let slopes = job.slopes(&at);
    let slopes = DMatrix::from_columns(
        &columns
            .iter()
            .map(|k| slopes.column(*k).into_owned())
            .collect::<Vec<_>>(),
    );
    let is_known = slopes.iter().chain(misses.iter()).all(|v| v.is_finite());
    if !is_known {
        return None;
    }
    let sizes = DVector::from_fn(columns.len(), |k, _| {
        let size = slopes.column(k).norm();
        if size > 0.0 { size } else { 1.0 }
    });
    let mut scaled = slopes;
    for (k, size) in sizes.iter().enumerate() {
        scaled.column_mut(k).unscale_mut(*size);
    }
    let svd = SVD::try_new(scaled.clone(), true, true, f64::EPSILON, 1000)?;
    let step = svd.solve(&misses, 1e-10).ok()?;
    let chi2 = (misses - scaled * &step).norm_squared();
    for (k, (step, size)) in columns.iter().zip(step.iter().zip(&sizes)) {
        at[*k] += step / size;
    }
    let is_known = chi2.is_finite() && at.iter().all(|v| v.is_finite());
    is_known.then_some((chi2, at))
}

#[cfg(test)]
mod tests {
    use super::super::Curve;
    use super::*;

    fn data() -> Vec<Datum> {
        (0..60)
            .map(|i| Datum {
                time: f64::from(i) / 30.0,
                value: f64::from(i % 7),
                sigma: 0.1,
            })
            .collect()
    }

    fn simple_in(text: &str) -> Vec<String> {
        let curve = Curve::parse(text, "t").unwrap();
        let data = data();
        let job = Job::new(&curve, &data);
        let count = curve.parameters.len();
        let sizes = Sizes::of(&data);
        let at =
            |i: usize| DVector::from_fn(count, |k, _| guess(None, &sizes, spread(i, k, count)));
        let simple = simple(&job, &vec![None; count], &at);
        let names = curve.parameters.iter().zip(simple);
        names
            .filter(|(_, is)| *is)
            .map(|(n, _)| n.clone())
            .collect()
    }

    #[test]
    fn numbers_that_need_no_trying_are_known() {
        assert_eq!(simple_in("A*exp(-k*t) + c"), ["A", "c"]);
        assert_eq!(simple_in("x0 + v*t + a*t^2/2"), ["x0", "v", "a"]);
        assert_eq!(simple_in("A*sin(w*t + p)"), ["A"]);
        // Each alone, but not both.
        assert_eq!(simple_in("a*b*t + a"), ["a"]);
        assert_eq!(simple_in("(t - s)^2"), [] as [&str; 0]);
    }

    #[test]
    fn tries_fill_the_space() {
        for count in 1..=crate::custom::MAX_PARAMETERS {
            for k in 0..count {
                let mut parts: Vec<f64> = (0..MOST).map(|i| spread(i, k, count)).collect();
                parts.sort_by(f64::total_cmp);
                let widest = parts.windows(2).map(|p| p[1] - p[0]).fold(0.0, f64::max);
                assert!(widest < 0.04, "{k} of {count}: {widest}");
            }
        }
        // Two at a time, no box of a tenth by a tenth is empty.
        let mut seen = [[false; 10]; 10];
        for i in 0..MOST {
            let [a, b] = [0, 1].map(|k| (10.0 * spread(i, k, 2)) as usize);
            seen[a][b] = true;
        }
        assert!(seen.iter().flatten().all(|is| *is));
    }
}
