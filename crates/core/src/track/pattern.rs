//! The look of a disc, and least squares for how it has moved.

use super::crop::Crop;
use super::view::{Match, Pose};
use crate::geom::{Cov2, Point};
use nalgebra::{SMatrix, SVector};

/// Position, turn, size, contrast and brightness.
const UNKNOWNS: usize = 6;
const CONTRAST: usize = 0;
const SHIFT_X: usize = 2;
const SHIFT_Y: usize = 3;
const TURN: usize = 4;
const GROW: usize = 5;

type Unknowns = SVector<f64, UNKNOWNS>;
type Normal = SMatrix<f64, UNKNOWNS, UNKNOWNS>;

/// The soft edge of the disc, as fractions of the object's radius. It reaches
/// past the outline, because the outline is what fixes a plain ball's position.
const FULL: f64 = 1.05;
pub const NONE: f64 = 1.3;

/// The soft edge at a distance given as a fraction of the radius.
pub fn weight(distance: f64) -> f64 {
    falling(distance, FULL, NONE)
}

/// From 1 at `full` smoothly down to 0 at `none`.
fn falling(distance: f64, full: f64, none: f64) -> f64 {
    let t = ((none - distance) / (none - full)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One sample of the disc for every pixel in a square of side `side`.
pub struct Pattern {
    radius: f64,
    side: usize,
    offsets: Vec<Point>,
    /// What each unknown does to each sample.
    columns: Vec<[f32; UNKNOWNS]>,
    /// Every sample trusted alike.
    all: Trust,
}

/// Weights for a disc. Scenery just outside the outline misleads, so an object
/// with a pattern of its own is cut off at its outline. A plain one has nothing
/// but its outline, so there reach past it, and allow for a size slightly wrong.
fn mask(offsets: &[Point], slopes: &[(f32, f32)], radius: f64, step: f64) -> Vec<f32> {
    /// Share of all the detail that must lie well inside.
    const OWN: f64 = 0.15;
    let detail = |reach: f64| {
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for (_, (x, y)) in offsets
            .iter()
            .zip(slopes)
            .filter(|(o, _)| o.length() < reach)
        {
            let (x, y) = (f64::from(*x), f64::from(*y));
            (xx, xy, yy) = (xx + x * x, xy + x * y, yy + y * y);
        }
        // In whichever direction shows least.
        (xx + yy) / 2.0 - ((xx - yy) / 2.0).hypot(xy)
    };
    let patterned = detail(0.85 * radius - 1.5 * step) > OWN * detail(NONE * radius);
    let (full, none) = if patterned {
        (radius - 2.0 * step, radius)
    } else {
        (FULL * radius, NONE * radius)
    };
    offsets
        .iter()
        .map(|o| falling(o.length(), full, none) as f32)
        .collect()
}

/// How much say each sample has, and the least-squares solution that follows.
struct Trust {
    weights: Vec<f32>,
    solve: Normal,
}

impl Trust {
    fn new(columns: &[[f32; UNKNOWNS]], weights: Vec<f32>, radius: f64) -> Option<Self> {
        let mut upper = [[0.0f32; UNKNOWNS]; UNKNOWNS];
        for (c, w) in columns.iter().zip(&weights) {
            for (i, row) in upper.iter_mut().enumerate() {
                let k = w * c[i];
                for (sum, c) in row.iter_mut().zip(c) {
                    *sum += k * c;
                }
            }
        }
        let mut normal = Normal::from_fn(|i, j| f64::from(upper[i][j]));
        // Hold turn and size back by a little of what a fully patterned object
        // would show. This slows them, no more. A plain ball shows no turning, so
        // there hold it fast, or it would wander.
        const HOLD: f64 = 0.02;
        let slopes = normal[(SHIFT_X, SHIFT_X)] + normal[(SHIFT_Y, SHIFT_Y)];
        let patterned = slopes * radius * radius / 4.0;
        for k in [TURN, GROW] {
            let shows = normal[(k, k)] > HOLD * patterned;
            normal[(k, k)] += if shows { HOLD } else { 1e3 } * patterned;
        }
        let solve = normal.cholesky()?.inverse();
        Some(Self { weights, solve })
    }
}

impl Pattern {
    /// `None` if the disc about crop pixel `(i, j)` is featureless.
    pub fn new(crop: &Crop, i: usize, j: usize, radius: f64) -> Option<Self> {
        let step = f64::from(crop.step);
        let half = (NONE * radius / step).ceil().max(2.0) as i32;
        let value = |di: i32, dj: i32| {
            let x = (i as i32 + di).clamp(0, crop.width as i32 - 1) as usize;
            let y = (j as i32 + dj).clamp(0, crop.height as i32 - 1) as usize;
            crop.data[y * crop.width + x]
        };
        let grid: Vec<(i32, i32)> = (-half..=half)
            .flat_map(|dj| (-half..=half).map(move |di| (di, dj)))
            .collect();
        let offsets: Vec<Point> = grid
            .iter()
            .map(|(a, b)| Point::new(f64::from(*a), f64::from(*b)) * step)
            .collect();
        let slope = |(a, b): (i32, i32)| {
            // The slope of the cubic interpolator at a pixel centre.
            let half_step = 0.5 / step as f32;
            (
                (value(a + 1, b) - value(a - 1, b)) * half_step,
                (value(a, b + 1) - value(a, b - 1)) * half_step,
            )
        };
        let slopes: Vec<(f32, f32)> = grid.iter().map(|g| slope(*g)).collect();
        let weights = mask(&offsets, &slopes, radius, step);
        let total: f32 = weights.iter().sum();
        let values = || grid.iter().map(|(a, b)| value(*a, *b));
        let mean = values().zip(&weights).map(|(v, w)| w * v).sum::<f32>() / total;
        let variance = values()
            .zip(&weights)
            .map(|(v, w)| w * (v - mean).powi(2))
            .sum::<f32>()
            / total;
        // Less than one grey level of pattern is noise.
        if variance < 1.0 {
            return None;
        }
        let columns: Vec<[f32; UNKNOWNS]> = grid
            .iter()
            .zip(&offsets)
            .zip(&slopes)
            .map(|(((a, b), o), (sx, sy))| {
                let (x, y) = (o.x as f32, o.y as f32);
                let light = value(*a, *b) - mean;
                [light, 1.0, -sx, -sy, y * sx - x * sy, -(x * sx + y * sy)]
            })
            .collect();
        Some(Self {
            radius,
            side: (2 * half + 1) as usize,
            offsets,
            all: Trust::new(&columns, weights, radius)?,
            columns,
        })
    }

    /// Slide, turn, resize and relight the pattern until it matches best.
    pub fn fit(&self, crop: &Crop, from: Pose) -> Option<Match> {
        const STEPS: usize = 20;
        const CAREFUL_STEPS: usize = 10;
        const SETTLED: f64 = 1e-3;
        let mut pose = from;
        for _ in 0..STEPS {
            let last = pose;
            pose = self.improve(
                last,
                from,
                &self.explain(&self.sample(crop, last), &self.all),
            )?;
            if pose.centre.distance(last.centre) < 10.0 * SETTLED {
                break;
            }
        }
        // Scenery behind the rim, glints and anything in front do not move with
        // the object. Now that it nearly fits, give them less say.
        let mut trust = self.judge_samples(&self.sample(crop, pose), &self.all)?;
        let mut steps = 0.0;
        if super::lab::SWITCHES.get().no_careful {
            let mut found = self.report(crop, pose, &self.all);
            found.said.steps = -1.0;
            return Some(found);
        }
        for _ in 0..CAREFUL_STEPS {
            steps += 1.0;
            let last = pose;
            let seen = self.sample(crop, last);
            pose = self.improve(last, from, &self.explain(&seen, &trust))?;
            if pose.centre.distance(last.centre) < SETTLED {
                break;
            }
            trust = self.judge_samples(&seen, &trust)?;
        }
        let mut found = self.report(crop, pose, &trust);
        found.said.steps = steps;
        Some(found)
    }

    pub fn likeness(&self, crop: &Crop, pose: Pose) -> f64 {
        self.report(crop, pose, &self.all).score
    }

    /// The pose after one least-squares step, unless it has run away.
    fn improve(&self, pose: Pose, from: Pose, p: &Unknowns) -> Option<Pose> {
        let contrast = p[CONTRAST];
        if contrast.is_nan() || contrast <= 0.05 {
            return None;
        }
        let shift = Point::new(p[SHIFT_X], p[SHIFT_Y]) * (1.0 / contrast);
        let limit = 0.25 * self.radius;
        let grow = (p[GROW] / contrast).clamp(-0.1, 0.1);
        let next = Pose {
            centre: pose.place(shift * (limit / shift.length().max(limit))),
            angle: pose.angle + (p[TURN] / contrast).clamp(-0.2, 0.2),
            size: pose.size * (1.0 + grow),
        };
        let near = next.centre.distance(from.centre) <= self.radius * from.size;
        (near && (0.7..1.4).contains(&(next.size / from.size))).then_some(next)
    }

    /// The other picture seen through a posed disc.
    fn sample(&self, crop: &Crop, pose: Pose) -> Vec<f32> {
        let (sin, cos) = (pose.angle.sin() * pose.size, pose.angle.cos() * pose.size);
        let step = f64::from(crop.step);
        let (sin, cos) = ((sin / step) as f32, (cos / step) as f32);
        let (x0, y0) = crop.inside(pose.centre);
        self.offsets
            .iter()
            .zip(&self.all.weights)
            .map(|(o, w)| {
                if *w == 0.0 {
                    return 0.0;
                }
                let (x, y) = (o.x as f32, o.y as f32);
                crop.cubic(x0 + cos * x - sin * y, y0 + sin * x + cos * y)
            })
            .collect()
    }

    /// Weighted least squares for what was seen in terms of the columns.
    fn explain(&self, seen: &[f32], trust: &Trust) -> Unknowns {
        let mut right = [0.0f32; UNKNOWNS];
        for ((s, w), c) in seen.iter().zip(&trust.weights).zip(&self.columns) {
            let k = s * w;
            for (r, c) in right.iter_mut().zip(c) {
                *r += k * c;
            }
        }
        trust.solve * Unknowns::from(right.map(f64::from))
    }

    /// What is left after matching light and contrast.
    fn misfit(&self, seen: &[f32], trust: &Trust) -> (Vec<f32>, f64) {
        let p = self.explain(seen, trust);
        let (gain, base) = (p[CONTRAST] as f32, p[1] as f32);
        let left = seen
            .iter()
            .zip(&self.columns)
            .map(|(s, c)| s - gain * c[CONTRAST] - base)
            .collect();
        (left, p[CONTRAST])
    }

    /// Weigh samples by how well they agree, on the scale of the typical misfit
    /// (Holland and Welsch 1977, with Cauchy weights).
    fn judge_samples(&self, seen: &[f32], trust: &Trust) -> Option<Trust> {
        const CAUCHY: f32 = 2.385;
        /// Spread of a normal curve over its median distance from the middle.
        const TO_SIGMA: f32 = 1.4826;
        /// Rounding to whole grey levels alone leaves about this much.
        const LEAST: f32 = 0.5;
        let (left, _) = self.misfit(seen, trust);
        let mut sizes: Vec<f32> = left
            .iter()
            .zip(&self.all.weights)
            .filter(|(_, w)| **w > 0.5)
            .map(|(e, _)| e.abs())
            .collect();
        let middle = sizes.len() / 2;
        let typical = *sizes.select_nth_unstable_by(middle, f32::total_cmp).1;
        let scale = CAUCHY * (TO_SIGMA * typical).max(LEAST);
        let weights = left
            .iter()
            .zip(&self.all.weights)
            .map(|(e, w)| w / (1.0 + (e / scale).powi(2)))
            .collect();
        Trust::new(&self.columns, weights, self.radius)
    }

    fn report(&self, crop: &Crop, pose: Pose, trust: &Trust) -> Match {
        let seen = self.sample(crop, pose);
        let sum = |f: &dyn Fn(usize) -> f32| -> f64 {
            (0..seen.len())
                .map(|k| f64::from(self.all.weights[k] * f(k)))
                .sum()
        };
        let total = sum(&|_| 1.0);
        let mean = (sum(&|k| seen[k]) / total) as f32;
        let own = sum(&|k| self.columns[k][CONTRAST].powi(2));
        let theirs = sum(&|k| (seen[k] - mean).powi(2));
        let both = sum(&|k| self.columns[k][CONTRAST] * (seen[k] - mean));
        let (left, gain) = self.misfit(&seen, trust);
        let cov = self.position_cov(&left, gain, trust);
        let said = super::lab::Said {
            own: cov.sigma_max(),
            sectors: [4, 8, 16].map(|n| self.by_sector(&left, gain, trust, n).sigma_max()),
            gain,
            misfit: (sum(&|k| left[k].powi(2)) / own.max(1e-9)).sqrt(),
            steps: 0.0,
        };
        Match {
            pose,
            score: both / (own * theirs).sqrt().max(f64::MIN_POSITIVE),
            cov: pose.carry(cov),
            said,
        }
    }

    fn by_sector(&self, misfit: &[f32], gain: f64, trust: &Trust, count: usize) -> Cov2 {
        let row = |k: usize| -> [f32; UNKNOWNS] {
            std::array::from_fn(|c| (trust.solve[(k, c)] / gain) as f32)
        };
        let (rx, ry) = (row(SHIFT_X), row(SHIFT_Y));
        let dot = |r: &[f32; UNKNOWNS], c: &[f32; UNKNOWNS]| -> f32 {
            r.iter().zip(c).map(|(a, b)| a * b).sum()
        };
        let mut sums = vec![[0.0f64; 2]; count];
        for (k, (e, w)) in misfit.iter().zip(&trust.weights).enumerate() {
            let o = self.offsets[k];
            // Sectors centred on the axes.
            let turn = o.y.atan2(o.x) / std::f64::consts::TAU * count as f64;
            let n = turn.round().rem_euclid(count as f64) as usize % count;
            sums[n][0] += f64::from(e * w * dot(&rx, &self.columns[k]));
            sums[n][1] += f64::from(e * w * dot(&ry, &self.columns[k]));
        }
        sums.iter().fold(Cov2::default(), |cov, [x, y]| {
            cov + Cov2 {
                xx: x * x,
                xy: x * y,
                yy: y * y,
            }
        })
    }

    /// How far the misfit at each pixel pushes the position, summed allowing for
    /// neighbouring misfits being alike (White 1980; Conley 1999). Averaging the
    /// pushes over 3 x 3 before squaring counts pairs up to two pixels apart.
    fn position_cov(&self, misfit: &[f32], gain: f64, trust: &Trust) -> Cov2 {
        let row = |k: usize| -> [f32; UNKNOWNS] {
            std::array::from_fn(|c| (trust.solve[(k, c)] / gain) as f32)
        };
        let (rx, ry) = (row(SHIFT_X), row(SHIFT_Y));
        let dot = |r: &[f32; UNKNOWNS], c: &[f32; UNKNOWNS]| -> f32 {
            r.iter().zip(c).map(|(a, b)| a * b).sum()
        };
        let push: Vec<[f32; 2]> = misfit
            .iter()
            .zip(&trust.weights)
            .zip(&self.columns)
            .map(|((e, w), c)| [e * w * dot(&rx, c), e * w * dot(&ry, c)])
            .collect();
        let n = self.side;
        let mut cov = Cov2::default();
        // Weights vanish at the border, so nothing is lost by skipping it.
        for j in 1..n - 1 {
            for i in 1..n - 1 {
                let mut sum = [0.0f32; 2];
                for row in [j - 1, j, j + 1] {
                    for p in &push[row * n + i - 1..=row * n + i + 1] {
                        sum = [sum[0] + p[0], sum[1] + p[1]];
                    }
                }
                let [x, y] = sum.map(|s| f64::from(s) / 3.0);
                cov = cov
                    + Cov2 {
                        xx: x * x,
                        xy: x * y,
                        yy: y * y,
                    };
            }
        }
        cov
    }
}
