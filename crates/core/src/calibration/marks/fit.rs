//! Fit how evenly spaced marks along a straight ruler show in the picture.

use crate::calibration::Lens;
use crate::geom::Point;
use nalgebra::{Matrix6, Vector6};

/// The middle of the ruler in the picture (x, y), from there to its last mark (x, y),
/// the bulge of the lens, and the tilt: how much further from the camera the last mark
/// is than the middle, as a share of the distance.
pub type Numbers = Vector6<f64>;

pub const BULGE: usize = 4;
pub const TILT: usize = 5;

pub struct Fitted {
    pub numbers: Numbers,
    /// Each column is one standard error, independent of the others.
    pub root: Matrix6<f64>,
    /// The marks say something about every number.
    pub is_settled: bool,
}

/// How far along the ruler a mark is, from -1 at the first to 1 at the last.
fn along(i: usize, count: usize) -> f64 {
    2.0 * i as f64 / (count - 1) as f64 - 1.0
}

/// Where a place on the ruler shows.
pub fn seen(lens: Lens, n: &Numbers, along: f64) -> Point {
    let flat = Point::new(n[0], n[1]) + Point::new(n[2], n[3]) * (along / (1.0 + n[TILT] * along));
    let bulge = n[BULGE];
    Lens { bulge, ..lens }.bend(flat)
}

/// From where each mark should be to where it was placed, in standard errors.
pub fn misses(lens: Lens, marks: &[Point], n: &Numbers) -> Vec<Point> {
    let count = marks.len();
    let scale = 1.0 / lens.click_error();
    let miss = |(i, mark): (usize, &Point)| (*mark - seen(lens, n, along(i, count))) * scale;
    marks.iter().enumerate().map(miss).collect()
}

fn cost(lens: Lens, marks: &[Point], n: &Numbers) -> f64 {
    let squares = misses(lens, marks, n);
    squares.iter().map(|m| m.x * m.x + m.y * m.y).sum()
}

/// Least squares by Levenberg and Marquardt, over the first `free` numbers. The rest
/// stay at zero: 4 of them give a flat picture of the ruler, and all 6 a bent one.
pub fn fit(lens: Lens, marks: &[Point], free: usize) -> Fitted {
    let mut numbers = start(marks);
    let mut least = cost(lens, marks, &numbers);
    let mut damping = 1e-6;
    for _ in 0..60 {
        let (mut normal, right) = equations(lens, marks, &numbers, free);
        for i in 0..6 {
            normal[(i, i)] *= 1.0 + damping;
        }
        let step = normal.cholesky().map(|c| c.solve(&right));
        let mut next = numbers + step.unwrap_or_default();
        next[BULGE] = next[BULGE].clamp(-0.8, 0.8);
        next[TILT] = next[TILT].clamp(-0.6, 0.6);
        let found = cost(lens, marks, &next);
        if step.is_some() && found <= least {
            let is_done = least - found < 1e-9 * (1.0 + least);
            (numbers, least) = (next, found);
            damping = f64::max(damping / 10.0, 1e-12);
            if is_done {
                break;
            }
        } else {
            damping = damping.max(1e-9) * 10.0;
            if damping > 1e9 {
                break;
            }
        }
    }
    let (normal, _) = equations(lens, marks, &numbers, free);
    let (root, is_settled) = root_of_inverse(&normal);
    Fitted {
        numbers,
        root,
        is_settled,
    }
}

/// The best straight line with even steps.
fn start(marks: &[Point]) -> Numbers {
    let count = marks.len();
    let mean = marks.iter().fold(Point::default(), |sum, m| sum + *m) * (1.0 / count as f64);
    let steps = || marks.iter().enumerate().map(|(i, m)| (along(i, count), *m));
    let weight: f64 = steps().map(|(u, _)| u * u).sum();
    let half = steps().fold(Point::default(), |sum, (u, m)| sum + m * u) * (1.0 / weight);
    Numbers::new(mean.x, mean.y, half.x, half.y, 0.0, 0.0)
}

fn equations(
    lens: Lens,
    marks: &[Point],
    n: &Numbers,
    free: usize,
) -> (Matrix6<f64>, Vector6<f64>) {
    let mut normal = Matrix6::identity();
    let mut right = Vector6::zeros();
    normal.view_mut((0, 0), (free, free)).fill(0.0);
    let scale = 1.0 / lens.click_error();
    for (i, miss) in misses(lens, marks, n).into_iter().enumerate() {
        let u = along(i, marks.len());
        let slope = |k: usize| {
            let h = if k < BULGE { 1e-3 } else { 1e-5 };
            let (mut up, mut down) = (*n, *n);
            up[k] += h;
            down[k] -= h;
            (seen(lens, &up, u) - seen(lens, &down, u)) * (scale / (2.0 * h))
        };
        let slopes: Vec<Point> = (0..free).map(slope).collect();
        for (j, a) in slopes.iter().enumerate() {
            right[j] += a.x * miss.x + a.y * miss.y;
            for (k, b) in slopes.iter().enumerate() {
                normal[(j, k)] += a.x * b.x + a.y * b.y;
            }
        }
    }
    (normal, right)
}

/// A matrix whose square is the inverse, and whether there is one.
fn root_of_inverse(normal: &Matrix6<f64>) -> (Matrix6<f64>, bool) {
    // Pixels and bulges differ a thousandfold, so bring all to one size first.
    let size = Matrix6::from_diagonal(&normal.diagonal().map(|d| 1.0 / d.max(1e-24).sqrt()));
    let even = (size * normal * size).symmetric_eigen();
    let weights = even.eigenvalues.map(|e| 1.0 / e.max(1e-18).sqrt());
    let root = size * even.eigenvectors * Matrix6::from_diagonal(&weights);
    (root, even.eigenvalues.min() > 1e-12)
}
