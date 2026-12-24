//! Points, 2 x 2 covariances and measured values.

use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn distance(self, other: Self) -> f64 {
        (self - other).length()
    }

    /// Turn anticlockwise by `angle` radians, for axes with y up.
    pub fn rotated(self, angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        Self::new(c * self.x - s * self.y, s * self.x + c * self.y)
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl Add for Point {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Point {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

/// Covariance of a point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cov2 {
    pub xx: f64,
    pub xy: f64,
    pub yy: f64,
}

impl Cov2 {
    /// The same uncertainty in every direction.
    pub fn round(sigma: f64) -> Self {
        Self {
            xx: sigma * sigma,
            xy: 0.0,
            yy: sigma * sigma,
        }
    }

    pub fn sigma_x(self) -> f64 {
        self.xx.max(0.0).sqrt()
    }

    pub fn sigma_y(self) -> f64 {
        self.yy.max(0.0).sqrt()
    }

    /// Largest standard deviation in any direction.
    pub fn sigma_max(self) -> f64 {
        let mean = (self.xx + self.yy) / 2.0;
        let spread = ((self.xx - self.yy) / 2.0).hypot(self.xy);
        (mean + spread).max(0.0).sqrt()
    }

    /// `J C J'` for the Jacobian rows `[a, b]` and `[c, d]`.
    pub fn through(self, [[a, b], [c, d]]: [[f64; 2]; 2]) -> Self {
        let cross = |p: f64, q: f64, r: f64, s: f64| {
            p * r * self.xx + (p * s + q * r) * self.xy + q * s * self.yy
        };
        Self {
            xx: cross(a, b, a, b),
            xy: cross(a, b, c, d),
            yy: cross(c, d, c, d),
        }
    }
}

impl Add for Cov2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self {
            xx: self.xx + o.xx,
            xy: self.xy + o.xy,
            yy: self.yy + o.yy,
        }
    }
}

/// A value and its uncertainty.
///
/// `sigma` is scaled so that `value` plus or minus 1.96 `sigma` is a 95 %
/// interval. With plenty of points that is the standard uncertainty; with few it
/// is wider, because the noise level is then itself uncertain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub value: f64,
    pub sigma: f64,
}

impl Measured {
    pub const fn new(value: f64, sigma: f64) -> Self {
        Self { value, sigma }
    }
}

/// How much to widen a standard uncertainty whose noise level was itself judged
/// from few spare points, so that 1.96 of them still make a 95 % interval.
pub fn small_sample_widening(freedom: usize) -> f64 {
    const Z: f64 = 1.96;
    /// Student's t for 95 % with 1 to 10 to spare, where its expansion falls short.
    const FEW: [f64; 10] = [
        12.7062, 4.30265, 3.18245, 2.77645, 2.57058, 2.44691, 2.36462, 2.306, 2.26216, 2.22814,
    ];
    let freedom = freedom.max(1);
    if let Some(t) = FEW.get(freedom - 1) {
        return t / Z;
    }
    // Its expansion about the normal curve (Fisher 1925).
    let n = freedom as f64;
    let first = (Z.powi(3) + Z) / 4.0;
    let second = (5.0 * Z.powi(5) + 16.0 * Z.powi(3) + 3.0 * Z) / 96.0;
    (Z + first / n + second / (n * n)) / Z
}

/// As [`small_sample_widening`], when a noise level is worth a number of spare points
/// that isn't whole.
pub fn small_sample_widening_between(freedom: f64) -> f64 {
    let below = freedom.max(1.0).floor();
    let [low, high] = [0, 1].map(|more| small_sample_widening(below as usize + more));
    low + (high - low) * (freedom.max(1.0) - below)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_is_anticlockwise_with_y_up() {
        let p = Point::new(1.0, 0.0).rotated(std::f64::consts::FRAC_PI_2);
        assert!(p.distance(Point::new(0.0, 1.0)) < 1e-12);
    }

    #[test]
    fn widening_matches_tables_of_t() {
        // The first ten counts, and some of the rest.
        let first = [
            12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228,
        ];
        let rest = [(11, 2.201), (15, 2.131), (30, 2.042), (60, 2.000)];
        for (freedom, t) in (1..).zip(first).chain(rest) {
            let found = 1.96 * small_sample_widening(freedom);
            assert!(
                (found / t - 1.0).abs() < 0.0015,
                "{freedom}: {found} for {t}"
            );
        }
    }

    #[test]
    fn covariance_follows_a_rotation() {
        let c = Cov2 {
            xx: 4.0,
            xy: 0.0,
            yy: 1.0,
        };
        let turned = c.through([[0.0, -1.0], [1.0, 0.0]]);
        assert!((turned.xx - 1.0).abs() < 1e-12 && (turned.yy - 4.0).abs() < 1e-12);
        assert!((c.sigma_max() - 2.0).abs() < 1e-12);
    }
}
