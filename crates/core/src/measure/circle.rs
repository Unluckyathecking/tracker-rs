//! The circle through three or more places.
//!
//! The usual short cut (Kasa 1976) solves linear equations for the centre, and
//! makes a circle too small when only a short arc is seen. This minimises the
//! real distances from the circle instead, starting from the short cut. The
//! circle is described by a point on it, its direction there and its curvature,
//! which stay well behaved as an arc straightens, where the centre and radius run
//! off to infinity together.

use super::{MeasureError, Place, Reading, Ruler, in_world};
use crate::calibration::Mapping;
use crate::geom::{Cov2, Point, small_sample_widening};
use nalgebra::{Matrix3, SMatrix, Vector3};
use std::f64::consts::FRAC_PI_2;

/// A curvature known no better than this share of itself is refused. Beyond it
/// the radius could be almost anything on the large side.
const VAGUEST: f64 = 0.2;

/// Places count as separate when this many times further apart than their own
/// uncertainty, which is at least 10 pixels for two clicks. Any closer, and a slip can
/// turn the line between them by too much for the stated uncertainty to follow.
const APART: f64 = 14.0;

/// How much of the usual widening for few points to apply, as a power. So few
/// points cannot tell ordinary clicks from rough ones. All of it would make four
/// good clicks look far worse than three, and none of it would leave rough ones
/// far too sure.
const CAUTION: f64 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    /// Counted from [`Project::zero`](crate::project::Project::zero), whose own
    /// place is taken to be exact.
    pub centre: Point,
    /// From placing the points and the scale together. On a short arc the centre
    /// is far less certain along the arc's axis than across it.
    pub centre_cov: Cov2,
    pub radius: Reading,
    /// Typical distance of a point from the circle. None for three points, which
    /// always lie on one.
    pub spread: Option<f64>,
}

impl Ruler {
    /// The best circle through `places`.
    ///
    /// If the points stray from a circle by more than their own uncertainties
    /// allow, the uncertainties of the result grow to match. With only a few
    /// points to spare that can happen by chance, so they are then on the large
    /// side. Three points show nothing of their own error.
    pub fn circle(&self, places: &[Place]) -> Result<Circle, MeasureError> {
        let best = fit(&self.mapping, places)?;
        let scale = self.scale_covariance(|m| {
            let arc = fit(m, places)?.arc;
            let centre = arc.centre();
            Ok([centre.x, centre.y, arc.radius()])
        })?;
        let placing = best.centre_and_radius_cov();
        let both = placing + scale;
        Ok(Circle {
            centre: best.arc.centre(),
            centre_cov: Cov2 {
                xx: both[(0, 0)],
                xy: both[(0, 1)],
                yy: both[(1, 1)],
            },
            radius: Reading {
                value: best.arc.radius(),
                placing: placing[(2, 2)].sqrt(),
                scale: scale[(2, 2)].sqrt(),
            },
            spread: best.spread,
        })
    }
}

/// A circle by a point on it, the unit normal there and the curvature, whose
/// centre lies at `on + normal / bend`.
#[derive(Clone, Copy, Debug)]
struct Arc {
    on: Point,
    normal: Point,
    bend: f64,
}

struct Fitted {
    arc: Arc,
    /// Covariance of a slide along the normal, a turn and a change of curvature.
    cov: Matrix3<f64>,
    spread: Option<f64>,
}

impl Fitted {
    fn centre_and_radius_cov(&self) -> Matrix3<f64> {
        let Arc { normal, bend, .. } = self.arc;
        let side = normal.rotated(FRAC_PI_2) * (1.0 / bend);
        let pull = normal * (-1.0 / (bend * bend));
        let effect = Matrix3::new(
            normal.x,
            side.x,
            pull.x,
            normal.y,
            side.y,
            pull.y,
            0.0,
            0.0,
            -bend.signum() / (bend * bend),
        );
        effect * self.cov * effect.transpose()
    }
}

impl Arc {
    fn centre(&self) -> Point {
        self.on + self.normal * (1.0 / self.bend)
    }

    fn radius(&self) -> f64 {
        1.0 / self.bend.abs()
    }

    /// Signed distance of a point inside the curve, and how it changes with a
    /// slide along the normal, a turn, and the curvature.
    fn miss(&self, p: Point) -> (f64, Vector3<f64>) {
        let w = p - self.on;
        let (deep, far) = (dot(w, self.normal), dot(w, w));
        // Distance from the centre as a share of the radius. Written this way
        // nothing divides by a curvature of zero.
        let q = (w * self.bend - self.normal).length().max(1e-9);
        let top = 2.0 * deep - self.bend * far;
        let q_slope = (self.bend * far - deep) / q;
        let slope = Vector3::new(
            (self.bend * deep - 1.0) / q,
            dot(w, self.normal.rotated(FRAC_PI_2)) / q,
            (-far * (1.0 + q) - top * q_slope) / (1.0 + q).powi(2),
        );
        (top / (1.0 + q), slope)
    }

    fn moved(&self, step: &Vector3<f64>) -> Self {
        Self {
            on: self.on + self.normal * step[0],
            normal: self.normal.rotated(step[1]),
            bend: self.bend + step[2],
        }
    }

    /// Standard uncertainty of a place towards the centre.
    fn sigma_across(&self, p: Point, cov: Cov2) -> f64 {
        let outward = (p - self.on) * self.bend - self.normal;
        let d = outward * (1.0 / outward.length().max(1e-9));
        cov.through([[d.x, d.y], [0.0, 0.0]]).sigma_x()
    }
}

fn dot(a: Point, b: Point) -> f64 {
    a.x * b.x + a.y * b.y
}

fn fit(mapping: &Mapping, places: &[Place]) -> Result<Fitted, MeasureError> {
    if places.len() < 3 {
        return Err(MeasureError::TooFewPoints);
    }
    if !has_three_apart(places) {
        return Err(MeasureError::TooCrowded);
    }
    let points = places
        .iter()
        .map(|p| in_world(mapping, *p))
        .collect::<Result<Vec<_>, _>>()?;
    let mut arc = start(&points).ok_or(MeasureError::TooStraight)?;
    // Each point counts by how well it is known towards the centre, which needs
    // a first circle.
    for _ in 0..2 {
        let weighed: Vec<(Point, f64)> = points
            .iter()
            .map(|(p, cov)| (*p, arc.sigma_across(*p, *cov)))
            .collect();
        arc = refine(arc, &weighed);
    }
    let weighed: Vec<(Point, f64)> = points
        .iter()
        .map(|(p, cov)| (*p, arc.sigma_across(*p, *cov)))
        .collect();
    let (normal, _, chi2) = normal_equations(&arc, &weighed);
    let freedom = places.len() - 3;
    let strays = chi2 / freedom.max(1) as f64;
    // The size of a click is known beforehand, so a lucky fit does not shrink the
    // uncertainty, but a poor one does grow it.
    let excess = strays.max(1.0);
    let mut cov = invert(&normal).ok_or(MeasureError::TooStraight)? * excess;
    let doubt = cov[(2, 2)].sqrt();
    // Written so that a result that is not a number is refused too.
    let is_bent = doubt <= VAGUEST * arc.bend.abs();
    if !is_bent {
        return Err(MeasureError::TooStraight);
    }
    let one_sided = widening_for_skew(doubt / arc.bend.abs());
    let widen = Matrix3::from_diagonal(&Vector3::new(1.0, 1.0, one_sided));
    // A few points can also lie near a circle by luck, however rough they are.
    let unlucky = (strays * small_sample_widening(freedom).powf(2.0 * CAUTION)).max(excess);
    cov = widen * cov * widen * (unlucky / excess);
    let square: f64 = points.iter().map(|(p, _)| arc.miss(*p).0.powi(2)).sum();
    let spread = (freedom > 0).then(|| (square / places.len() as f64).sqrt());
    Ok(Fitted { arc, cov, spread })
}

/// Whether some three of the places are clearly separate.
fn has_three_apart(places: &[Place]) -> bool {
    let apart =
        |a: &Place, b: &Place| a.pixel.distance(b.pixel) > APART * (a.cov + b.cov).sigma_max();
    let n = places.len();
    (0..n).any(|i| {
        let others: Vec<&Place> = places[i + 1..]
            .iter()
            .filter(|p| apart(&places[i], p))
            .collect();
        (0..others.len()).any(|j| others[j + 1..].iter().any(|p| apart(others[j], p)))
    })
}

/// How much to widen the uncertainty of a curvature known to this share of itself,
/// so that 1.96 of the radius's still make a 95 % interval.
///
/// A curvature errs evenly either way, but its radius errs further on the large
/// side. When the share is large, every miss is a radius read too small, so one
/// side has to keep the whole 5 % that two sides usually share.
fn widening_for_skew(share: f64) -> f64 {
    const ONE_SIDED: f64 = 1.645;
    (ONE_SIDED / 1.96 / (1.0 - ONE_SIDED * share)).max(1.0)
}

/// Kasa's circle, which is good enough to start from.
fn start(points: &[(Point, Cov2)]) -> Option<Arc> {
    let share = 1.0 / points.len() as f64;
    let middle = points.iter().fold(Point::default(), |a, (p, _)| a + *p) * share;
    let mut m = SMatrix::<f64, 2, 2>::zeros();
    let mut right = SMatrix::<f64, 2, 1>::zeros();
    for (p, _) in points {
        let d = *p - middle;
        let v = SMatrix::<f64, 2, 1>::new(d.x, d.y);
        m += v * v.transpose();
        right += v * (dot(d, d) / 2.0);
    }
    let is_spread_out = m.determinant() > 1e-14 * m.trace().powi(2);
    if !is_spread_out {
        return None;
    }
    let c = m.try_inverse()? * right;
    let centre = Point::new(c[0], c[1]);
    let radius = (dot(centre, centre) + m.trace() * share).sqrt();
    // From the middle of the points towards the centre, if they differ.
    let away = centre.length();
    let normal = if away > 1e-9 * radius {
        centre * (1.0 / away)
    } else {
        Point::new(1.0, 0.0)
    };
    Some(Arc {
        on: middle + centre - normal * radius,
        normal,
        bend: 1.0 / radius,
    })
}

fn normal_equations(arc: &Arc, points: &[(Point, f64)]) -> (Matrix3<f64>, Vector3<f64>, f64) {
    let (mut normal, mut right, mut chi2) = (Matrix3::zeros(), Vector3::zeros(), 0.0);
    for (p, sigma) in points {
        let (miss, slope) = arc.miss(*p);
        let (miss, slope) = (miss / sigma, slope / *sigma);
        normal += slope * slope.transpose();
        right -= slope * miss;
        chi2 += miss * miss;
    }
    (normal, right, chi2)
}

/// Levenberg-Marquardt, as for the curves fitted against time.
fn refine(mut arc: Arc, points: &[(Point, f64)]) -> Arc {
    let mut damping = 1e-3;
    let (mut normal, mut right, mut chi2) = normal_equations(&arc, points);
    for _ in 0..200 {
        let mut damped = normal;
        for k in 0..3 {
            damped[(k, k)] *= 1.0 + damping;
        }
        let Some(back) = invert(&damped) else {
            break;
        };
        let next = arc.moved(&(back * right));
        let (n, r, c) = normal_equations(&next, points);
        if c.is_finite() && c <= chi2 {
            let done = chi2 - c <= 1e-14 * chi2;
            (arc, normal, right, chi2) = (next, n, r, c);
            damping /= 10.0;
            if done {
                break;
            }
        } else {
            damping *= 10.0;
            if damping > 1e12 {
                break;
            }
        }
    }
    arc
}

/// Invert after scaling, because lengths, angles and curvatures differ in size.
fn invert(m: &Matrix3<f64>) -> Option<Matrix3<f64>> {
    let size = Matrix3::from_diagonal(&m.diagonal().map(|d| 1.0 / d.sqrt()));
    Some(size * (size * m * size).try_inverse()? * size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::{CLICK_SIGMA, Calibration};
    use crate::synth::Noise;

    /// `count` points evenly along an arc of 300 pixels' radius, shaken.
    fn arc(degrees: f64, count: u32, sigma: f64, rng: &mut Noise) -> Vec<Place> {
        (0..count)
            .map(|i| {
                let turn = degrees.to_radians() * (f64::from(i) / f64::from(count - 1) - 0.5);
                let at = Point::new(300.0 * turn.sin(), 300.0 * turn.cos());
                let error = Point::new(rng.gaussian(), rng.gaussian()) * sigma;
                Place::click(Point::new(500.0, 500.0) - at + error, CLICK_SIGMA)
            })
            .collect()
    }

    #[test]
    fn slopes_match_small_moves() {
        let p = Point::new(3.0, -1.0);
        for bend in [0.0, 0.2, -0.3] {
            let arc = Arc {
                on: Point::new(0.5, 0.2),
                normal: Point::new(0.6, 0.8),
                bend,
            };
            for k in 0..3 {
                let mut step = Vector3::zeros();
                step[k] = 1e-6;
                let change = arc.moved(&step).miss(p).0 - arc.moved(&-step).miss(p).0;
                assert!(
                    (change / 2e-6 - arc.miss(p).1[k]).abs() < 1e-7,
                    "{bend} {k}"
                );
            }
        }
    }

    #[test]
    fn a_short_arc_does_not_shrink_the_circle() {
        const RUNS: usize = 1000;
        let mapping = Calibration::pixels(1280, 720)
            .mapping(Point::default())
            .unwrap();
        let mut rng = Noise::new(12);
        let (mut short_cut, mut fitted) = (Vec::new(), Vec::new());
        for _ in 0..RUNS {
            let places = arc(20.0, 10, 0.5, &mut rng);
            let points: Vec<_> = places
                .iter()
                .map(|p| in_world(&mapping, *p).unwrap())
                .collect();
            short_cut.push(start(&points).unwrap().radius());
            fitted.extend(fit(&mapping, &places).map(|f| f.arc.radius()));
        }
        // An arc this short is still clear of a straight line.
        assert!(fitted.len() > RUNS * 99 / 100, "{}", fitted.len());
        let middle = |mut r: Vec<f64>| {
            r.sort_by(f64::total_cmp);
            r[r.len() / 2] / 300.0
        };
        let (short_cut, fitted) = (middle(short_cut), middle(fitted));
        println!(
            "PASSMARK radius from a 20 degree arc: {fitted:.4}, by the short cut {short_cut:.4}"
        );
        assert!(short_cut < 0.95, "{short_cut}");
        assert!((fitted - 1.0).abs() < 0.02, "{fitted}");
    }
}
