//! The look of the object, and least squares for how it has moved.

use super::crop::Crop;
use super::shape::Shape;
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

/// The soft edge of the shape, as fractions of its narrow radius. It reaches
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

/// One sample of the shape for every pixel in a square of side `side`.
pub struct Pattern {
    /// How far its parts are from the middle, taken together.
    radius: f64,
    side: usize,
    offsets: Vec<Point>,
    /// What each unknown does to each sample.
    columns: Vec<[f32; UNKNOWNS]>,
    /// Every sample trusted alike.
    all: Trust,
    /// As `all`, but it cannot turn. For a plain ball in brightness.
    held: Option<Trust>,
    /// Cut from a colour plane.
    is_colour: bool,
    /// Middle of a round outline, if it has one. In brightness only if the ball is plain.
    pivot: Option<Point>,
}

/// Error of a place that leaves nothing in the misfit, in pixels, as when coding moves the
/// whole outline or repeats a picture. Found by trial, in a colour plane and in brightness.
const UNSEEN_IN_COLOUR: f64 = 0.02;
const UNSEEN: f64 = 0.01;

/// How many times larger the variance of a place in brightness is than the misfit shows, from
/// linked noise, scenery, blur and coding together. Found by trial on clips from raw to heavily
/// coded: a little too much for raw ones, a little too small for heavily coded ones. Few samples
/// need no more of it.
const WIDENING: f64 = 3.0 * 3.0;

/// Where the middle of a round outline is. Its slopes all point at it, so turning the object
/// about it changes nothing there. `None` if there is no such outline near the drawn one.
fn middle_of_outline(offsets: &[Point], slopes: &[(f32, f32)], radius: f64) -> Option<Point> {
    /// The drawn circle can be this much too small or too large.
    const NEAR: f64 = 0.2;
    /// A circle further off its middle was not drawn round this outline.
    const FAR: f64 = 0.25;
    /// How much of the slopes may point past the middle. All directions alike would be half,
    /// and plain balls seldom have a hundredth. The edges of a stripe that reaches the outline
    /// have more, and would draw the middle to one side. Found by trial.
    const ASTRAY: f64 = 0.01;
    /// On a smaller ball, in pixels, a stripe does not show in that way.
    const SMALL: f64 = 8.0;
    if radius < SMALL {
        return None;
    }
    let rim = || {
        let near = |o: &Point| (o.length() / radius - 1.0).abs() <= NEAR;
        let slopes = slopes.iter().map(|(x, y)| (f64::from(*x), f64::from(*y)));
        offsets.iter().zip(slopes).filter(move |(o, _)| near(o))
    };
    // Least squares for the place that the lines along all slopes pass closest to.
    let (mut xx, mut xy, mut yy, mut right) = (0.0, 0.0, 0.0, Point::default());
    for (o, (x, y)) in rim() {
        let past = o.x * y - o.y * x;
        (xx, xy, yy) = (xx + x * x, xy + x * y, yy + y * y);
        right = right + Point::new(y, -x) * past;
    }
    let spread = xx * yy - xy * xy;
    if spread <= 0.0 {
        return None;
    }
    let middle = Point::new(
        (xx * right.x + xy * right.y) / spread,
        (xy * right.x + yy * right.y) / spread,
    );
    let astray: f64 = rim()
        .map(|(o, (x, y))| {
            let from = *o - middle;
            (from.x * y - from.y * x).powi(2) / from.length().powi(2).max(f64::MIN_POSITIVE)
        })
        .sum();
    let is_round = astray <= ASTRAY * (xx + yy);
    (is_round && middle.length() <= FAR * radius).then_some(middle)
}

/// Where the middle of a plain ball is in brightness. `None` if it shows a mark by which it can
/// be seen to turn, or has no clear outline.
///
/// The rule for colour is of no use here. Shading and scenery at the outline make it miss half
/// of the plain balls, and it takes a ball with a spot inside a clean outline for a plain one.
fn middle_of_plain(offsets: &[Point], slopes: &[(f32, f32)], radius: f64) -> Option<Point> {
    /// The outline is sought this near the drawn one at first, as a share of the radius.
    const NEAR: f64 = 0.25;
    /// And then this near the one found, as a share of the radius and at least in pixels.
    const NARROW: (f64, f64) = (0.1, 2.0);
    const ROUNDS: usize = 3;
    /// A circle further off its middle was not drawn round this outline.
    const FAR: f64 = 0.3;
    /// How much of the slopes at the outline may point past the middle. Found by trial.
    const ASTRAY: f64 = 0.03;
    /// Only what is well inside the outline tells of marks.
    const INSIDE: f64 = 0.85;
    /// How strong slopes round the middle may be on average, beyond what noise has everywhere,
    /// as a share of those at the outline, squared. A mark shows less on a small ball, in pixels,
    /// and one that turns must not be held. Found by trial.
    const MARKED: f64 = 0.002;
    const MARKED_SMALL: f64 = 0.001;
    const SMALL: f64 = 10.0;
    const FEWEST: usize = 5;
    /// Spread of a normal curve over its median distance from the middle.
    const TO_SIGMA: f64 = 1.4826;

    let all = || {
        let slopes = slopes.iter().map(|(x, y)| (f64::from(*x), f64::from(*y)));
        offsets.iter().copied().zip(slopes)
    };
    let past = |from: Point, (x, y): (f64, f64)| from.x * y - from.y * x;
    let (mut middle, mut out, mut astray) = (Point::default(), radius, 0.0);
    for round in 0..ROUNDS {
        let band = if round == 0 {
            NEAR * radius
        } else {
            (NARROW.0 * radius).max(NARROW.1)
        };
        // Steep slopes belong to the outline, faint ones to scenery and noise.
        let rim: Vec<(Point, (f64, f64), f64)> = all()
            .filter(|(o, _)| (o.distance(middle) - out).abs() <= band)
            .map(|(o, (x, y))| (o, (x, y), x * x + y * y))
            .collect();
        // Least squares for the place that the lines along all slopes pass closest to.
        let (mut xx, mut xy, mut yy, mut right) = (0.0, 0.0, 0.0, Point::default());
        for (o, (x, y), steep) in &rim {
            (xx, xy, yy) = (xx + steep * x * x, xy + steep * x * y, yy + steep * y * y);
            right = right + Point::new(*y, -*x) * (steep * past(*o, (*x, *y)));
        }
        let spread = xx * yy - xy * xy;
        if spread <= 1e-6 * (xx + yy).powi(2) {
            return None;
        }
        middle = Point::new(
            (xx * right.x + xy * right.y) / spread,
            (xy * right.x + yy * right.y) / spread,
        );
        if middle.length() > FAR * radius {
            return None;
        }
        let total = xx + yy;
        let mean = |f: &dyn Fn(Point, (f64, f64)) -> f64| {
            let sum: f64 = rim
                .iter()
                .map(|(o, s, steep)| steep * f(*o - middle, *s))
                .sum();
            sum / total
        };
        out = mean(&|from, (x, y)| (x * x + y * y) * from.length());
        astray = mean(&|from, slope| {
            past(from, slope).powi(2) / from.length().powi(2).max(f64::MIN_POSITIVE)
        });
    }
    if astray >= ASTRAY {
        return None;
    }
    // The slopes round the middle are what a turn shows in.
    let mut round: Vec<f64> = all()
        .map(|(o, slope)| (o - middle, slope))
        .filter(|(from, _)| from.length() < INSIDE * out && from.length() > 0.0)
        .map(|(from, slope)| (past(from, slope) / from.length()).abs())
        .collect();
    if round.len() < FEWEST {
        return None;
    }
    let mean = round.iter().map(|r| r * r).sum::<f64>() / round.len() as f64;
    let half = round.len() / 2;
    let typical = TO_SIGMA * *round.select_nth_unstable_by(half, f64::total_cmp).1;
    let (steep, count) = all()
        .filter(|(o, _)| (o.distance(middle) - out).abs() < 1.0)
        .fold((0.0, 0.0), |(sum, n), (_, (x, y))| {
            (sum + x * x + y * y, n + 1.0)
        });
    let marked = if radius < SMALL { MARKED_SMALL } else { MARKED };
    ((mean - typical * typical).abs() * count < marked * steep).then_some(middle)
}

/// Weights for a shape. Scenery just outside the outline misleads, so an object
/// with a pattern of its own is cut off at its outline. A plain one has nothing
/// but its outline, so there reach past it, and allow for a size slightly wrong.
fn mask(offsets: &[Point], slopes: &[(f32, f32)], shape: Shape, step: f64) -> Vec<f32> {
    /// Share of all the detail that must lie well inside.
    const OWN: f64 = 0.15;
    let radius = shape.narrow();
    let detail = |reach: f64| {
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for (_, (x, y)) in offsets
            .iter()
            .zip(slopes)
            .filter(|(o, _)| shape.out(**o) < reach)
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
        .map(|o| falling(shape.out(*o), full, none) as f32)
        .collect()
}

/// How much say each sample has, and the least-squares solution that follows.
struct Trust {
    weights: Vec<f32>,
    solve: Normal,
    /// The object is not allowed to turn.
    is_held: bool,
}

impl Trust {
    fn new(
        columns: &[[f32; UNKNOWNS]],
        weights: Vec<f32>,
        radius: f64,
        is_held: bool,
    ) -> Option<Self> {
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
        if is_held {
            normal[(TURN, TURN)] += 1e9 * patterned;
        }
        let solve = normal.cholesky()?.inverse();
        Some(Self {
            weights,
            solve,
            is_held,
        })
    }
}

impl Pattern {
    /// `None` if the shape about crop pixel `(i, j)` is featureless.
    pub fn new(crop: &Crop, (i, j): (usize, usize), shape: Shape, is_colour: bool) -> Option<Self> {
        let step = f64::from(crop.step);
        let radius = shape.spread();
        let half = (shape.reach(NONE) / step).ceil().max(2.0) as i32;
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
        let weights = mask(&offsets, &slopes, shape, step);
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
        let pivot = match shape {
            Shape::Disc(radius) if is_colour => middle_of_outline(&offsets, &slopes, radius),
            Shape::Disc(radius) => middle_of_plain(&offsets, &slopes, radius),
            Shape::Block(_) => None,
        };
        let held = if pivot.is_some() && !is_colour {
            Some(Trust::new(&columns, weights.clone(), radius, true)?)
        } else {
            None
        };
        Some(Self {
            radius,
            side: (2 * half + 1) as usize,
            all: Trust::new(&columns, weights, radius, false)?,
            held,
            is_colour,
            pivot,
            offsets,
            columns,
        })
    }

    pub fn pivot(&self) -> Option<Point> {
        self.pivot
    }

    /// Slide, turn, resize and relight the pattern until it matches best.
    ///
    /// Nothing shows whether a plain ball turns, so it is held. What seems to be a turn is noise,
    /// and would swing a point beside the middle round it. Only where it then matches badly, as
    /// when a streak changes its direction, may it turn.
    pub fn fit(&self, crop: &Crop, from: Pose) -> Option<Match> {
        /// A match worse than this, or with a size more different than this, is tried again.
        /// Found by trial: blurred balls of 6 to 9 pixels are lost otherwise.
        const GOOD: f64 = 0.95;
        const SAME_SIZE: f64 = 0.01;
        let Some(held) = &self.held else {
            return self.fit_with(crop, from, &self.all);
        };
        let upright = Pose { angle: 0.0, ..from };
        let still = self.fit_with(crop, upright, held);
        let is_good =
            |m: &Match| m.score > GOOD && (m.pose.size / from.size).ln().abs() < SAME_SIZE;
        if still.as_ref().is_some_and(is_good) {
            return still;
        }
        let free = self.fit_with(crop, from, &self.all);
        match (still, free) {
            (Some(still), Some(free)) if free.score <= still.score => Some(still),
            (still, free) => free.or(still),
        }
    }

    fn fit_with(&self, crop: &Crop, from: Pose, all: &Trust) -> Option<Match> {
        const STEPS: usize = 20;
        const CAREFUL_STEPS: usize = 10;
        const SETTLED: f64 = 1e-3;
        let mut pose = from;
        for _ in 0..STEPS {
            let last = pose;
            pose = self.improve(last, from, &self.explain(&self.sample(crop, last), all))?;
            if pose.centre.distance(last.centre) < 10.0 * SETTLED {
                break;
            }
        }
        // Scenery behind the rim, glints and anything in front do not move with
        // the object. Now that it nearly fits, give them less say.
        let mut trust = self.judge_samples(&self.sample(crop, pose), all)?;
        for _ in 0..CAREFUL_STEPS {
            let last = pose;
            let seen = self.sample(crop, last);
            pose = self.improve(last, from, &self.explain(&seen, &trust))?;
            if pose.centre.distance(last.centre) < SETTLED {
                break;
            }
            trust = self.judge_samples(&seen, &trust)?;
        }
        Some(self.report(crop, pose, &trust))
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
        Trust::new(&self.columns, weights, self.radius, trust.is_held)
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
        Match {
            pose,
            score: both / (own * theirs).sqrt().max(f64::MIN_POSITIVE),
            cov: pose.carry(cov),
        }
    }

    /// How far the misfit at each pixel pushes the position, summed allowing for
    /// neighbouring misfits being alike (White 1980; Conley 1999). Averaging the
    /// pushes over 5 x 5 before squaring counts pairs up to four pixels apart.
    /// [`widening`](Self::widening) allows for what that misses, and [`UNSEEN`] for what no
    /// misfit shows.
    fn position_cov(&self, misfit: &[f32], gain: f64, trust: &Trust) -> Cov2 {
        let row = |k: usize| -> [f32; UNKNOWNS] {
            std::array::from_fn(|c| (trust.solve[(k, c)] / gain) as f32)
        };
        let (mut rx, mut ry) = (row(SHIFT_X), row(SHIFT_Y));
        if let Some(pivot) = self.pivot {
            // The place goes with the pivot, which a turn moves as well.
            let turn = row(TURN);
            for (k, t) in turn.into_iter().enumerate() {
                rx[k] -= pivot.y as f32 * t;
                ry[k] += pivot.x as f32 * t;
            }
        }
        let dot = |r: &[f32; UNKNOWNS], c: &[f32; UNKNOWNS]| -> f32 {
            r.iter().zip(c).map(|(a, b)| a * b).sum()
        };
        let push: Vec<[f32; 2]> = misfit
            .iter()
            .zip(&trust.weights)
            .zip(&self.columns)
            .map(|((e, w), c)| [e * w * dot(&rx, c), e * w * dot(&ry, c)])
            .collect();
        let cov = self.sum_squares(&push);
        let (k, unseen) = if self.is_colour {
            (self.widening(), UNSEEN_IN_COLOUR)
        } else {
            (WIDENING, UNSEEN)
        };
        Cov2 {
            xx: k * cov.xx,
            xy: k * cov.xy,
            yy: k * cov.yy,
        } + Cov2::round(unseen)
    }

    /// Squares of the pushes, each averaged with those up to two pixels away.
    fn sum_squares(&self, push: &[[f32; 2]]) -> Cov2 {
        const REACH: usize = 2;
        let n = self.side;
        let across = (2 * REACH + 1) as f64;
        let around = |k: usize| k.saturating_sub(REACH)..(k + REACH + 1).min(n);
        let mut cov = Cov2::default();
        for j in 0..n {
            for i in 0..n {
                let mut sum = [0.0f32; 2];
                for row in around(j) {
                    for p in &push[row * n..][around(i)] {
                        sum = [sum[0] + p[0], sum[1] + p[1]];
                    }
                }
                let [x, y] = sum.map(|s| f64::from(s) / across);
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

    /// How many times larger the variance of a place in a colour plane is than the misfit
    /// shows.
    fn widening(&self) -> f64 {
        /// Smoothing by [1 2 1] gives a neighbour 2/3 of the same noise and the next 1/6, so
        /// a sample is worth 1 / LINKED of one along each axis.
        const LINKED: f64 = 1.0 + 2.0 * (2.0 / 3.0 + 1.0 / 6.0);
        /// What an average over 5 counts of that: pairs one apart by 4/5, two apart by 3/5.
        const COUNTED: f64 = 1.0 + 2.0 * (2.0 / 3.0 * 0.8 + 1.0 / 6.0 * 0.6);
        /// Matching takes up part of the noise of an object with few samples. Found by trial.
        const TAKEN_UP: f64 = 8.0;
        /// Coding moves parts of an edge together, which looks like less error than it is. Found
        /// by trial on clips coded with x264. It is too much for pictures that were never coded.
        const CODED: f64 = 1.2 * 1.2;
        let samples: f64 = self.all.weights.iter().map(|w| f64::from(*w)).sum();
        let separate = samples / (LINKED * LINKED);
        CODED * (LINKED / COUNTED).powi(2) * (1.0 + TAKEN_UP / separate)
    }
}
