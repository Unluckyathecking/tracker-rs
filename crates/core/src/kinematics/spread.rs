//! How far a smoothed speed or acceleration may be from the truth.
//!
//! The scatter of single places is only part of it. Errors of neighbouring frames can
//! go together, which smoothing doesn't average out, and a window flattens motion that
//! bends more than a quadratic can. Both are judged here from quartics through longer
//! stretches of the same track.

use super::{Datum, median, nearest_range};
use crate::geom::small_sample_widening_between;
use nalgebra::{SMatrix, SVector};

/// Points in a stretch: enough for a quartic to leave a link between neighbours to see.
const STRETCH: usize = 15;
/// The same in a run too short to have many stretches.
const SHORT_STRETCH: usize = 11;
/// Runs this long, and tracks with as many stretches as one has, are judged by stretches.
const LONG: usize = 2 * STRETCH;
/// Constant to fourth power.
const POWERS: usize = 5;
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
    /// Real scatter over the stated.
    level: f64,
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
    /// `few` is the scatter to use when there are too few points to see links.
    pub(super) fn judge(runs: &[Vec<Datum>], few: f64) -> Self {
        let steps = runs.iter().flat_map(|run| run.windows(2));
        let step = median(steps.map(|p| p[1].time - p[0].time).collect());
        let stretches: Vec<Vec<Stretch>> = runs.iter().map(|run| cut(run, STRETCH)).collect();
        let usual = median(stretches.iter().flatten().map(|s| s.half).collect());
        // Misfit across a gap is not noise.
        let whole = |s: &&Stretch| s.half <= 1.5 * usual;
        let mut misfits: Vec<f64> = stretches
            .iter()
            .flatten()
            .filter(whole)
            .map(Stretch::misfit)
            .collect();
        if misfits.len() <= LONG - STRETCH {
            return Self {
                level: few,
                link: 0.0,
                step,
                fair: 1.0,
                worst: f64::INFINITY,
            };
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
        let expected = Expected::new();
        let points: usize = runs.iter().map(Vec::len).sum();
        let link = Some(expected.link(together / own))
            .filter(|link| *link > CLEAR_LINK / (points as f64).sqrt())
            .unwrap_or(0.0);
        let left = expected.own(link);
        Self {
            level: (own / (count * left)).sqrt().max(LEAST)
                * small_sample_widening_between(spare_points(&good)),
            link,
            step,
            fair: left / (STRETCH - POWERS) as f64,
            worst,
        }
    }

    /// Variance of a weighted sum of places.
    fn variance(&self, points: &[Datum], weights: impl Iterator<Item = f64>) -> f64 {
        let parts: Vec<f64> = weights.zip(points).map(|(w, p)| w * p.sigma).collect();
        let mut sum: f64 = parts.iter().map(|part| part * part).sum();
        if self.link > 0.0 {
            for (j, later) in parts.iter().enumerate() {
                for (i, earlier) in parts[..j].iter().enumerate() {
                    let between = points[j].time - points[i].time;
                    let frames = (between / self.step).round().max(1.0);
                    sum += 2.0 * earlier * later * self.link.powi(frames as i32);
                }
            }
        }
        sum.max(0.0) * self.level * self.level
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

impl Expected {
    fn new() -> Self {
        let even: Vec<Datum> = (0..STRETCH)
            .map(|i| Datum {
                time: i as f64,
                value: 0.0,
                sigma: 1.0,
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

/// A quartic through some neighbouring points.
struct Stretch {
    middle: f64,
    /// Half of the time it lasts.
    half: f64,
    /// Coefficients of the third and fourth powers of the time from the middle.
    bend: [f64; 2],
    /// Each point's share in them.
    shares: Vec<[f64; 2]>,
    /// Sum of the squares of what is left over, in stated uncertainties.
    own: f64,
    /// Sum of the products of neighbours.
    together: f64,
}

fn cut(run: &[Datum], length: usize) -> Vec<Stretch> {
    let stretches: Option<Vec<Stretch>> = run.windows(length).map(Stretch::new).collect();
    stretches.unwrap_or_default()
}

impl Stretch {
    fn new(points: &[Datum]) -> Option<Self> {
        let (first, last) = (points.first()?, points.last()?);
        let (middle, half) = (
            (first.time + last.time) / 2.0,
            (last.time - first.time) / 2.0,
        );
        let shares = shares::<POWERS>(points, middle, half)?;
        let above = |p: &Datum| p.value - first.value;
        let curve = shares
            .iter()
            .zip(points)
            .fold(SVector::<f64, POWERS>::zeros(), |sum, (share, p)| {
                sum + share * above(p)
            });
        let left: Vec<f64> = points
            .iter()
            .map(|p| (above(p) - powers::<POWERS>((p.time - middle) / half).dot(&curve)) / p.sigma)
            .collect();
        let real = |c: &SVector<f64, POWERS>| [c[3] / half.powi(3), c[4] / half.powi(4)];
        Some(Self {
            middle,
            half,
            bend: real(&curve),
            shares: shares.iter().map(real).collect(),
            own: left.iter().map(|r| r * r).sum(),
            together: left.windows(2).map(|r| r[0] * r[1]).sum(),
        })
    }

    /// Sum of squares for each point to spare.
    fn misfit(&self) -> f64 {
        self.own / (self.shares.len() - POWERS) as f64
    }
}

/// How a run bends more than a quadratic can.
pub(super) struct Bends<'a> {
    points: &'a [Datum],
    window: usize,
    noise: &'a Noise,
    length: usize,
    stretches: Vec<Stretch>,
    /// Variance of each stretch's bend.
    variances: Vec<[f64; 2]>,
}

impl<'a> Bends<'a> {
    pub(super) fn new(points: &'a [Datum], window: usize, noise: &'a Noise) -> Self {
        let length = if points.len() >= LONG {
            STRETCH.max(2 * window + 1)
        } else {
            SHORT_STRETCH.max(window + window / 2)
        }
        .min(points.len());
        let stretches = if length > POWERS {
            cut(points, length)
        } else {
            Vec::new()
        };
        let variance = |(first, stretch): (usize, &Stretch)| {
            [0, 1].map(|k| noise.variance(&points[first..], stretch.shares.iter().map(|s| s[k])))
        };
        let variances = stretches.iter().enumerate().map(variance).collect();
        Self {
            points,
            window,
            noise,
            length,
            stretches,
            variances,
        }
    }

    /// Standard uncertainty of the speed and of the acceleration at a point.
    pub(super) fn sigmas(&self, i: usize) -> Option<[f64; 2]> {
        let range = nearest_range(self.points, i, self.window);
        let (points, now) = (&self.points[range.clone()], self.points[i].time);
        let unit = points
            .iter()
            .map(|p| (p.time - now).abs())
            .fold(0.0, f64::max);
        let shares = shares::<3>(points, now, unit)?;
        let holding = (range.end.saturating_sub(self.length)..=range.start)
            .filter(|first| *first < self.stretches.len())
            .min_by(|a, b| {
                self.stretches[*a]
                    .misfit()
                    .total_cmp(&self.stretches[*b].misfit())
            });
        let misfit = holding.map_or(0.0, |first| self.stretches[first].misfit());
        // Nothing smooth fits near a bounce, so its misfit counts as scatter there.
        let rougher = if misfit > self.noise.worst {
            (misfit / self.noise.fair / self.noise.level.powi(2)).max(1.0)
        } else {
            1.0
        };
        let bend = holding.map_or([0.0; 2], |first| self.bend_squared(first));
        let off = holding.map_or(0.0, |first| now - self.stretches[first].middle);
        Some([1, 2].map(|k| {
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
            (self.noise.variance(points, weights()) * rougher + missed).sqrt()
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
        let good: Vec<usize> = near.filter(|i| is_good(&self.stretches[*i])).collect();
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

fn powers<const N: usize>(u: f64) -> SVector<f64, N> {
    SVector::from_fn(|k, _| u.powi(k as i32))
}

/// Each point's share in the coefficients of the polynomial that fits them best, in
/// powers of the time from `middle` over `unit`.
fn shares<const N: usize>(
    points: &[Datum],
    middle: f64,
    unit: f64,
) -> Option<Vec<SVector<f64, N>>> {
    if points.len() < N || unit <= 0.0 {
        return None;
    }
    // Only their ratios matter, and squares of tiny lengths would be lost.
    let typical = points[0].sigma;
    let rows: Vec<(SVector<f64, N>, f64)> = points
        .iter()
        .map(|p| {
            (
                powers((p.time - middle) / unit),
                (typical / p.sigma).powi(2),
            )
        })
        .collect();
    let normal = rows
        .iter()
        .fold(SMatrix::<f64, N, N>::zeros(), |sum, (row, weight)| {
            sum + row * row.transpose() * *weight
        });
    let inverse = normal.try_inverse()?;
    Some(
        rows.iter()
            .map(|(row, weight)| inverse * row * *weight)
            .collect(),
    )
}
