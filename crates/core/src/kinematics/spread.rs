//! How far a smoothed speed or acceleration may be from the truth.
//!
//! The scatter of single places is only part of it. Errors of neighbouring frames can
//! go together, which smoothing doesn't average out, and a window flattens motion that
//! bends more than a quadratic can. Both are judged here from quartics through longer
//! stretches of the same track.

use super::noise::hidden_by;
use super::{Datum, Errors, median, nearest_range};
use crate::geom::small_sample_widening_between;
use nalgebra::SMatrix;
use std::ops::Range;
use std::sync::LazyLock;
use stretch::{POWERS, Stretch, cut, powers, shares, usual_half};

mod stretch;

/// Points in a stretch: enough for a quartic to leave a link between neighbours to see.
const STRETCH: usize = 15;
/// The same in a run too short to have many stretches.
const SHORT_STRETCH: usize = 11;
/// Runs this long, and tracks with as many stretches as one has, are judged by stretches.
const LONG: usize = 2 * STRETCH;
/// Stretches to either side whose bends are averaged, since one alone is too noisy.
const NEIGHBOURS: usize = 7;
/// A stretch that fits this many times worse than a good one holds a bounce or a slip.
/// By chance, fewer than one in a million do.
const OUTLYING: f64 = 9.0;
/// How far a link must stand clear of chance, in standard deviations of about 1/√n.
const CLEAR_LINK: f64 = 2.5;
/// How many times its own variance the bend of a short run must reach to count.
const CLEAR_BEND: f64 = 9.0;
/// No track is free of error, even one that never moves.
const LEAST: f64 = 0.1;

/// The errors of single places.
pub(super) struct Noise {
    /// Real scatter over the stated, or each point's own if there are too few to see links.
    level: Option<f64>,
    /// How much larger the errors are than each point's own scatter shows.
    hidden: f64,
    /// Correlation between the errors of neighbouring frames.
    link: f64,
    /// Usual time between frames.
    step: f64,
    /// What a good stretch leaves for each point to spare, over the scatter squared.
    fair: f64,
    /// A stretch that leaves more than this is outlying.
    worst: f64,
}

impl Noise {
    /// Separate errors, of the size that each point has.
    pub(super) fn separate(runs: &[Vec<Datum>]) -> Self {
        let steps = runs.iter().flat_map(|run| run.windows(2));
        Self {
            level: None,
            hidden: 1.0,
            link: 0.0,
            step: median(steps.map(|p| p[1].time - p[0].time).collect()),
            fair: 1.0,
            worst: f64::INFINITY,
        }
    }

    /// Errors that may be linked, or separate ones if there are too few points to see.
    pub(super) fn judge(runs: &[Vec<Datum>]) -> Self {
        let separate = Self::separate(runs);
        let step = separate.step;
        let stretches: Vec<Vec<Stretch>> = runs.iter().map(|run| cut(run, STRETCH)).collect();
        let usual = usual_half(stretches.iter().flatten(), STRETCH, step);
        // Misfit across a gap is not noise.
        let whole = |s: &&Stretch| s.is_whole(usual);
        let mut misfits: Vec<f64> = stretches
            .iter()
            .flatten()
            .filter(whole)
            .map(Stretch::misfit)
            .collect();
        if misfits.len() <= LONG - STRETCH {
            return separate;
        }
        misfits.sort_by(f64::total_cmp);
        // Not the median: quick bounces can spoil more than half.
        let worst = (OUTLYING * misfits[misfits.len() / 4]).max(LEAST * LEAST);
        let is_good = |s: &&Stretch| whole(s) && s.misfit() <= worst;
        let good: Vec<Vec<&Stretch>> = stretches
            .iter()
            .map(|run| run.iter().filter(is_good).collect())
            .collect();
        let count = good.iter().flatten().count() as f64;
        let own: f64 = good.iter().flatten().map(|s| s.own).sum();
        let together: f64 = good.iter().flatten().map(|s| s.together).sum();
        let points: usize = runs.iter().map(Vec::len).sum();
        let link = Some(EXPECTED.link(together / own))
            .filter(|link| *link > CLEAR_LINK / (points as f64).sqrt())
            .unwrap_or(0.0);
        let left = EXPECTED.own(link);
        let level = (own / (count * left)).sqrt().max(LEAST);
        Self {
            level: Some(level * small_sample_widening_between(spare_points(&good))),
            hidden: 1.0,
            link,
            step,
            fair: left / (STRETCH - POWERS) as f64,
            worst,
        }
    }

    /// The same scatter, if neighbours are linked at least this much.
    pub(super) fn at_least(&self, link: f64) -> Self {
        let link = link.max(self.link);
        let shown = |link| EXPECTED.own(link).sqrt();
        Self {
            level: self.level.map(|l| l * shown(self.link) / shown(link)),
            hidden: hidden_by(link),
            link,
            ..*self
        }
    }

    /// How much of each point's error the next one keeps.
    fn fades(&self, points: &[Datum]) -> Vec<f64> {
        let kept = |p: &[Datum]| self.link.powf((p[1].time - p[0].time) / self.step);
        std::iter::once(0.0)
            .chain(points.windows(2).map(kept))
            .collect()
    }

    /// Variance of a weighted sum of places.
    fn variance(&self, points: &[Datum], fades: &[f64], weights: impl Iterator<Item = f64>) -> f64 {
        let (mut sum, mut last, mut carried) = (0.0, 0.0, 0.0);
        for ((weight, point), fade) in weights.zip(points).zip(fades) {
            let part = weight * point.sigma * self.level_at(point);
            carried = (carried + last) * fade;
            sum += part * (part + 2.0 * carried);
            last = part;
        }
        sum.max(0.0)
    }

    fn level_at(&self, point: &Datum) -> f64 {
        self.level.unwrap_or(point.noise * self.hidden)
    }
}

/// How many spare points the stretches of each run are worth together. Those that
/// overlap add only their new points.
fn spare_points(runs: &[Vec<&Stretch>]) -> f64 {
    let each = (STRETCH - POWERS) as f64;
    runs.iter()
        .filter(|run| !run.is_empty())
        .map(|run| each + (run.len() - 1) as f64 * each / STRETCH as f64)
        .sum()
}

/// What a quartic leaves of errors with a link, for a stretch of even points.
struct Expected {
    /// Sum of squares, by powers of the link.
    own: [f64; STRETCH],
    /// Sum of the products of neighbours, by powers of the link.
    together: [f64; STRETCH],
}

/// The same for every track.
static EXPECTED: LazyLock<Expected> = LazyLock::new(Expected::new);

impl Expected {
    fn new() -> Self {
        let even: Vec<Datum> = (0..STRETCH)
            .map(|i| Datum {
                time: i as f64,
                value: 0.0,
                sigma: 1.0,
                noise: 1.0,
            })
            .collect();
        let half = (STRETCH - 1) as f64 / 2.0;
        // The points always hold a quartic.
        let shares = shares::<POWERS>(&even, half, half).unwrap_or_default();
        let mut left = SMatrix::<f64, STRETCH, STRETCH>::identity();
        for (j, share) in shares.iter().enumerate() {
            for (i, point) in even.iter().enumerate() {
                left[(i, j)] -= powers::<POWERS>((point.time - half) / half).dot(share);
            }
        }
        let shift =
            SMatrix::<f64, STRETCH, STRETCH>::from_fn(|i, j| f64::from(u8::from(j == i + 1)));
        let neighbours = left.transpose() * shift * left;
        let by_lag = |m: &SMatrix<f64, STRETCH, STRETCH>| {
            let mut sums = [0.0; STRETCH];
            for i in 0..STRETCH {
                for j in 0..STRETCH {
                    sums[i.abs_diff(j)] += m[(i, j)];
                }
            }
            sums
        };
        Self {
            own: by_lag(&left),
            together: by_lag(&neighbours),
        }
    }

    fn own(&self, link: f64) -> f64 {
        at(&self.own, link)
    }

    /// The link that leaves neighbours this much alike.
    fn link(&self, alike: f64) -> f64 {
        let (mut low, mut high) = (0.0, 0.95);
        for _ in 0..30 {
            let middle = (low + high) / 2.0;
            if at(&self.together, middle) < alike * at(&self.own, middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }
}

fn at(terms: &[f64], x: f64) -> f64 {
    terms.iter().rev().fold(0.0, |sum, term| sum * x + term)
}

/// How a run bends more than a quadratic can.
pub(super) struct Bends<'a> {
    points: &'a [Datum],
    window: usize,
    noise: &'a Noise,
    length: usize,
    fades: Vec<f64>,
    /// A link that need not show, and what it makes each point keep.
    assumed: Option<(&'a Noise, Vec<f64>)>,
    /// None if only the scatter is wanted.
    stretches: Vec<Stretch>,
    /// Half of the time that stretches without a gap last.
    usual: f64,
    /// Variance of each stretch's bend.
    variances: Vec<[f64; 2]>,
}

impl<'a> Bends<'a> {
    pub(super) fn new(
        points: &'a [Datum],
        window: usize,
        noise: &'a Noise,
        assumed: Option<&'a Noise>,
        errors: Errors,
    ) -> Self {
        let length = if points.len() >= LONG {
            STRETCH.max(2 * window + 1)
        } else {
            SHORT_STRETCH.max(window + window / 2)
        }
        .min(points.len());
        let stretches = if length > POWERS && errors != Errors::Scatter {
            cut(points, length)
        } else {
            Vec::new()
        };
        let fades = noise.fades(points);
        let variance = |(first, stretch): (usize, &Stretch)| {
            let shares = |k: usize| stretch.shares.iter().map(move |s| s[k]);
            [0, 1].map(|k| noise.variance(&points[first..], &fades[first..], shares(k)))
        };
        let variances = stretches.iter().enumerate().map(variance).collect();
        Self {
            points,
            window,
            noise,
            length,
            usual: usual_half(stretches.iter(), length, noise.step),
            fades,
            assumed: assumed.map(|noise| (noise, noise.fades(points))),
            stretches,
            variances,
        }
    }

    fn is_whole(&self, first: usize) -> bool {
        self.stretches[first].is_whole(self.usual)
    }

    /// The stretch about a window that fits best.
    fn holding(&self, window: &Range<usize>) -> Option<usize> {
        let about = (window.end.saturating_sub(self.length)..=window.start)
            .filter(|first| *first < self.stretches.len());
        let misfit = |first: &usize| self.stretches[*first].misfit();
        let best = |a: &usize, b: &usize| misfit(a).total_cmp(&misfit(b));
        let whole = about.clone().filter(|first| self.is_whole(*first));
        whole.min_by(best).or_else(|| about.min_by(best))
    }

    /// Standard uncertainty of the speed and of the acceleration at a point.
    pub(super) fn sigmas(&self, i: usize) -> Option<[f64; 2]> {
        self.sigmas_at(i, self.points[i].time, [1, 2])
    }

    /// Standard uncertainty of these derivatives, 0 for the place, at a time that the points
    /// about `i` are used for.
    pub(super) fn sigmas_at<const N: usize>(
        &self,
        i: usize,
        now: f64,
        of: [usize; N],
    ) -> Option<[f64; N]> {
        let range = nearest_range(self.points, i, self.window);
        let points = &self.points[range.clone()];
        let unit = points
            .iter()
            .map(|p| (p.time - now).abs())
            .fold(0.0, f64::max);
        let shares = shares::<3>(points, now, unit)?;
        let holding = self.holding(&range);
        let misfit = holding.map_or(0.0, |first| self.stretches[first].misfit());
        // Nothing smooth fits near a bounce, so its misfit counts as scatter there.
        let rougher = if misfit > self.noise.worst {
            (misfit / self.noise.fair / self.noise.level_at(&self.points[i]).powi(2)).max(1.0)
        } else {
            1.0
        };
        let bend = holding.map_or([0.0; 2], |first| self.bend_squared(first));
        let off = holding.map_or(0.0, |first| now - self.stretches[first].middle);
        Some(of.map(|k| {
            let to_real = [1.0, 1.0 / unit, 2.0 / (unit * unit)][k];
            let weights = || shares.iter().map(|share| share[k] * to_real);
            let from = |power: i32| -> f64 {
                weights()
                    .zip(points)
                    .map(|(w, p)| w * (p.time - now).powi(power))
                    .sum()
            };
            let (third, fourth) = (from(3).powi(2), from(4).powi(2));
            // Away from its middle, a stretch's fourth power bends as a third does.
            let missed = third * (bend[0] + (4.0 * off).powi(2) * bend[1]) + fourth * bend[1];
            let of = |noise: &Noise, fades: &[f64]| {
                noise.variance(points, &fades[range.start..], weights())
            };
            let seen = of(self.noise, &self.fades);
            let assumed = self.assumed.as_ref().map_or(0.0, |(n, f)| of(n, f));
            let scatter = seen.max(assumed);
            (scatter * rougher + missed).sqrt()
        }))
    }

    /// Mean squares of the bends about a stretch, without what noise adds to them.
    fn bend_squared(&self, first: usize) -> [f64; 2] {
        let is_good = |s: &Stretch| s.misfit() <= self.noise.worst;
        if !is_good(&self.stretches[first]) {
            return self.stretches[first].bend.map(|b| b * b);
        }
        let near =
            first.saturating_sub(NEIGHBOURS)..self.stretches.len().min(first + NEIGHBOURS + 1);
        let alike =
            |i: &usize| is_good(&self.stretches[*i]) && self.is_whole(*i) == self.is_whole(first);
        let good: Vec<usize> = near.filter(alike).collect();
        let clear = if self.points.len() >= LONG {
            1.0
        } else {
            CLEAR_BEND
        };
        [0, 1].map(|k| {
            let mean = |of: &dyn Fn(usize) -> f64| {
                good.iter().map(|i| of(*i)).sum::<f64>() / good.len() as f64
            };
            let square = mean(&|i| self.stretches[i].bend[k].powi(2));
            let noise = mean(&|i| self.variances[i][k]);
            if square > clear * noise {
                square - noise
            } else {
                0.0
            }
        })
    }
}
