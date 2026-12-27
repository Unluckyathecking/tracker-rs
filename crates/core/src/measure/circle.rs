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
use std::f64::consts::{FRAC_PI_2, PI, TAU};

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

/// Points that stray this many times further than their own errors are not on a circle.
/// Clicks twice as rough as usual hardly ever do.
const FAR_OFF: f64 = 4.0;

/// Points that stray less than this share of how deep their arc is are on one, however well
/// each is known. A real pendulum or wheel is no truer.
const TRUE_ENOUGH: f64 = 0.005;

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
    /// How far round it the points go, in radians: a whole turn without the widest gap.
    pub reach: f64,
    /// Whether the points stray so far that they are not on a circle. Then the uncertainties
    /// mean nothing.
    pub is_off: bool,
}

impl Ruler {
    /// The best circle through `places`.
    ///
    /// If the points stray from a circle by more than their own uncertainties
    /// allow, the uncertainties of the result grow to match. With only a few
    /// points to spare that can happen by chance, so they are then on the large
    /// side. Three points show nothing of their own error.
    pub fn circle(&self, places: &[Place]) -> Result<Circle, MeasureError> {
        let points = apart_in_world(&self.mapping, places)?;
        let best = fit(&points)?;
        let scale = self.scale_covariance(|m| {
            let arc = fit(&apart_in_world(m, places)?)?.arc;
            let centre = arc.centre();
            Ok([centre.x, centre.y, arc.radius()])
        })?;
        best.circle(best.own(|_| 1.0), scale, 0.0)
    }

    /// How far out a short length at each of these pixels would be, as a fraction, if the
    /// sides typed for the scale were changed to give this circle its real radius: one
    /// standard error. `placing` is that of the radius, as a fraction. What placing the scale
    /// does to the circle and to a length close by is much the same, and then cancels. Far
    /// away it adds up.
    pub fn errors_if_set_by(
        &self,
        circle: &[Point],
        placing: f64,
        pixels: &[Point],
    ) -> Result<Vec<f64>, MeasureError> {
        const STEP: f64 = 4.0;
        let places: Vec<Place> = circle.iter().map(|at| Place::click(*at, 1.0)).collect();
        let steps = [Point::new(STEP, 0.0), Point::new(0.0, STEP)];
        let (doubts, share) = self.doubts();
        let mut sums = vec![[placing * placing; 2]; pixels.len()];
        for [up, down] in doubts {
            let radius = |m| Ok::<_, MeasureError>(fit(&apart_in_world(m, &places)?)?.arc.radius());
            let circle = (radius(up)? / radius(down)?).ln();
            for (at, sums) in pixels.iter().zip(&mut sums) {
                for (step, sum) in steps.iter().zip(sums) {
                    let long =
                        |m: &Mapping| m.to_world(*at + *step).distance(m.to_world(*at - *step));
                    let change = ((long(up) / long(down)).ln() - circle) * share;
                    *sum += change * change;
                }
            }
        }
        let worst = sums.iter().map(|[across, up]| across.max(*up).sqrt());
        Ok(worst.collect())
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

/// The best circle through some points, before anything is said of how sure it is.
pub(crate) struct Fitted {
    arc: Arc,
    points: Vec<Point>,
    /// The error of each point towards the centre.
    across: Vec<f64>,
    /// Covariance of a slide along the normal, a turn and a change of curvature, if every
    /// point had an error of its own.
    cov: Matrix3<f64>,
    /// Mean square of how far points stray, in those errors.
    strays: f64,
}

impl Fitted {
    /// What the errors that points have to themselves do to the arc. `linked` is by how much
    /// more they do it, as a variance, than if neighbours had nothing in common.
    pub fn own(&self, linked: impl Fn(usize) -> f64) -> Matrix3<f64> {
        let mut sum = Matrix3::zeros();
        for (k, (p, sigma)) in self.points.iter().zip(&self.across).enumerate() {
            let slope = self.arc.miss(*p).1 / *sigma;
            sum += slope * slope.transpose() * linked(k);
        }
        // The size of a click is known beforehand, so a lucky fit does not shrink the
        // uncertainty, but a poor one does grow it.
        self.cov * sum * self.cov * self.strays.max(1.0)
    }

    /// How many times further points stray than their errors say, or 1 if they don't.
    pub fn roughness(&self) -> f64 {
        self.strays.max(1.0).sqrt()
    }

    /// How much larger the variances may be than the points show. A few can lie near a circle
    /// by luck, however rough they are.
    fn luck(&self) -> f64 {
        let few = small_sample_widening(self.freedom()).powf(2.0 * CAUTION);
        (self.strays * few / self.strays.max(1.0)).max(1.0)
    }

    /// What an error does to the arc that moves each point by so much.
    pub fn moved(&self, by: impl Fn(usize) -> Point) -> Matrix3<f64> {
        let mut right = Vector3::zeros();
        for (k, (p, sigma)) in self.points.iter().zip(&self.across).enumerate() {
            let slope = self.arc.miss(*p).1;
            right -= slope * dot(by(k), self.arc.inward(*p)) / (sigma * sigma);
        }
        let step = self.cov * right;
        step * step.transpose()
    }

    /// Away from the centre at this place, one long.
    pub fn outward(&self, p: Point) -> Point {
        self.arc.inward(p) * -self.arc.bend.signum()
    }

    fn freedom(&self) -> usize {
        self.points.len() - 3
    }

    /// Turn what errors do to the arc into what they do to the centre and the radius.
    pub fn centre_and_radius_cov(&self, arc: Matrix3<f64>) -> Matrix3<f64> {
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
        effect * arc * effect.transpose()
    }

    /// The circle, given what placing the points does to the arc, and the scale to the centre
    /// and the radius. Points that stray no further than `least` are on it, whatever is said
    /// of their errors.
    pub fn circle(
        &self,
        placing: Matrix3<f64>,
        scale: Matrix3<f64>,
        least: f64,
    ) -> Result<Circle, MeasureError> {
        let arc = &self.arc;
        let doubt = placing[(2, 2)].sqrt() / arc.bend.abs();
        // Written so that a result that is not a number is refused too.
        let is_bent = doubt <= VAGUEST;
        if !is_bent {
            return Err(MeasureError::TooStraight);
        }
        let widen = Matrix3::from_diagonal(&Vector3::new(1.0, 1.0, widening_for_skew(doubt)));
        let placing = self.centre_and_radius_cov(widen * placing * widen * self.luck());
        let both = placing + scale;
        let square: f64 = self.points.iter().map(|p| arc.miss(*p).0.powi(2)).sum();
        let spread = (square / self.points.len() as f64).sqrt();
        let (centre, radius) = (arc.centre(), arc.radius());
        let reach = reach(&self.points, centre);
        let depth = radius * (1.0 - (reach / 2.0).min(PI).cos());
        let is_off = self.freedom() > 0
            && self.strays > FAR_OFF * FAR_OFF
            && spread > least.max(TRUE_ENOUGH * depth);
        Ok(Circle {
            centre,
            centre_cov: Cov2 {
                xx: both[(0, 0)],
                xy: both[(0, 1)],
                yy: both[(1, 1)],
            },
            radius: Reading {
                value: radius,
                placing: placing[(2, 2)].sqrt(),
                scale: scale[(2, 2)].sqrt(),
            },
            spread: (self.freedom() > 0).then_some(spread),
            reach,
            is_off,
        })
    }
}

/// A whole turn round a centre without the widest gap between points.
fn reach(points: &[Point], centre: Point) -> f64 {
    let turn = |p: &Point| (p.y - centre.y).atan2(p.x - centre.x);
    let mut turns: Vec<f64> = points.iter().map(turn).collect();
    turns.sort_by(f64::total_cmp);
    let (Some(first), Some(last)) = (turns.first(), turns.last()) else {
        return 0.0;
    };
    let gaps = turns.windows(2).map(|pair| pair[1] - pair[0]);
    TAU - gaps.fold(first + TAU - last, f64::max)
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

    /// The way in which a point's distance inside the curve grows, one long.
    fn inward(&self, p: Point) -> Point {
        let back = self.normal - (p - self.on) * self.bend;
        back * (1.0 / back.length().max(1e-9))
    }

    /// Standard uncertainty of a place towards the centre.
    fn sigma_across(&self, p: Point, cov: Cov2) -> f64 {
        let d = self.inward(p);
        cov.through([[d.x, d.y], [0.0, 0.0]]).sigma_x()
    }
}

fn dot(a: Point, b: Point) -> f64 {
    a.x * b.x + a.y * b.y
}

/// The places in real units, if there are enough of them and they are apart.
fn apart_in_world(mapping: &Mapping, places: &[Place]) -> Result<Vec<(Point, Cov2)>, MeasureError> {
    if places.len() < 3 {
        return Err(MeasureError::TooFewPoints);
    }
    if !has_three_apart(places) {
        return Err(MeasureError::TooCrowded);
    }
    places.iter().map(|p| in_world(mapping, *p)).collect()
}

/// The best circle through at least three points in real units.
pub(crate) fn fit(points: &[(Point, Cov2)]) -> Result<Fitted, MeasureError> {
    let freedom = points.len().checked_sub(3);
    let freedom = freedom.ok_or(MeasureError::TooFewPoints)?;
    let mut arc = start(points).ok_or(MeasureError::TooStraight)?;
    let weigh = |arc: &Arc| -> Vec<(Point, f64)> {
        let weighed = points.iter();
        weighed
            .map(|(p, cov)| (*p, arc.sigma_across(*p, *cov)))
            .collect()
    };
    // Each point counts by how well it is known towards the centre, which needs
    // a first circle.
    for _ in 0..2 {
        arc = refine(arc, &weigh(&arc));
    }
    let weighed = weigh(&arc);
    let (normal, _, chi2) = normal_equations(&arc, &weighed);
    let (points, across) = weighed.into_iter().unzip();
    Ok(Fitted {
        arc,
        points,
        across,
        cov: invert(&normal).ok_or(MeasureError::TooStraight)?,
        strays: chi2 / freedom.max(1) as f64,
    })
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
            let points = apart_in_world(&mapping, &places).unwrap();
            short_cut.push(start(&points).unwrap().radius());
            fitted.extend(fit(&points).map(|f| f.arc.radius()));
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
