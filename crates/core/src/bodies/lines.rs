//! Straight lines through several coordinates seen in the same frames.

use crate::geom::small_sample_widening;
use crate::kinematics::Sample;
use nalgebra::DMatrix;

/// Fewest frames that both give a velocity and show how noisy it is.
pub const MIN_FRAMES: usize = 5;

/// The least scatter to believe, as a fraction of the stated uncertainty. No
/// track is free of error, even one that never moves.
pub const LEAST: f64 = 0.1;

/// Speeding up or slowing down to allow for, in m/s^2, whether or not it shows.
/// Trolleys, gliders and pucks on a level bench mostly slow by less than this.
pub const USUAL: f64 = 0.15;

/// Velocities along x and y of each object in turn.
pub struct Lines {
    pub slopes: Vec<f64>,
    /// How fast each slope is changing. Nothing for an average.
    pub changing: Vec<f64>,
    /// How the slopes err together. A shaken camera or a mistimed frame moves
    /// every coordinate at once, and that shows in the scatter about the lines.
    pub cov: DMatrix<f64>,
    /// Further variance of each slope, from friction that cannot be seen.
    pub unseen: Vec<f64>,
    pub frames: usize,
    /// Spare frames that the noise was judged from.
    pub freedom: usize,
    /// Whether each coordinate strays from its line by more than noise or, given a
    /// time, from even slowing down or speeding up.
    pub bent: Vec<bool>,
    /// Uncertainty of the least certain acceleration, before any is allowed for.
    /// Zero for averages, which ignore it.
    pub acceleration_error: f64,
}

/// One coordinate and its line.
struct Line {
    slope: f64,
    changing: f64,
    /// How much each frame's position adds to the slope.
    pull: Vec<f64>,
    /// Stated uncertainty of each position.
    sigma: Vec<f64>,
    /// Distance of each point from the line, over its uncertainty.
    miss: Vec<f64>,
    unseen: f64,
    bent: bool,
    acceleration_error: f64,
}

/// Fit a line to each coordinate of each object. A row holds one frame, with a
/// sample for each object. There must be at least [`MIN_FRAMES`] rows.
///
/// The slopes are averages over the frames or, given a time, those at that
/// moment, allowing for friction.
pub fn fit_lines(rows: &[Vec<Sample>], at: Option<f64>) -> Lines {
    let times: Vec<f64> = rows.iter().map(|r| r[0].time).collect();
    let coordinate = |body: usize, along_y: bool| {
        let data = rows.iter().map(|r| {
            let s = r[body];
            if along_y {
                (s.position.y, s.cov.sigma_y())
            } else {
                (s.position.x, s.cov.sigma_x())
            }
        });
        let (values, sigma): (Vec<f64>, Vec<f64>) = data.unzip();
        line(&times, &values, sigma, at)
    };
    let lines: Vec<Line> = (0..rows[0].len())
        .flat_map(|body| [coordinate(body, false), coordinate(body, true)])
        .collect();
    let freedom = rows.len() - if at.is_some() { 3 } else { 2 };
    let cov = DMatrix::from_fn(lines.len(), lines.len(), |a, b| {
        covariance(&lines[a], &lines[b], a == b, freedom)
    });
    Lines {
        slopes: lines.iter().map(|l| l.slope).collect(),
        changing: lines.iter().map(|l| l.changing).collect(),
        cov,
        unseen: lines.iter().map(|l| l.unseen).collect(),
        frames: rows.len(),
        freedom,
        bent: lines.iter().map(|l| l.bent).collect(),
        acceleration_error: (lines.iter().map(|l| l.acceleration_error)).fold(0.0, f64::max),
    }
}

/// Of two slopes, from how their points stray from the lines together.
fn covariance(a: &Line, b: &Line, same: bool, freedom: usize) -> f64 {
    let together: f64 = a.miss.iter().zip(&b.miss).map(|(p, q)| p * q).sum();
    let mut noise = together / freedom as f64;
    if same {
        noise = noise.max(LEAST * LEAST);
    }
    let shares = (a.pull.iter().zip(&a.sigma)).zip(b.pull.iter().zip(&b.sigma));
    noise * shares.map(|((p, s), (q, t))| p * s * q * t).sum::<f64>()
}

/// Times measured from their weighted middle.
struct Clock {
    time: Vec<f64>,
    weight: Vec<f64>,
    middle: f64,
}

impl Clock {
    fn new(times: &[f64], sigma: &[f64]) -> Self {
        let weight: Vec<f64> = sigma.iter().map(|s| s.powi(-2)).collect();
        let total: f64 = weight.iter().sum();
        let middle = times.iter().zip(&weight).map(|(t, w)| t * w).sum::<f64>() / total;
        Self {
            time: times.iter().map(|t| t - middle).collect(),
            weight,
            middle,
        }
    }

    fn dot(&self, a: &[f64], b: &[f64]) -> f64 {
        let products = a.iter().zip(b).zip(&self.weight);
        products.map(|((a, b), w)| a * b * w).sum()
    }

    /// The slope of the best line in time, and what it leaves of `v`.
    fn straighten(&self, v: &[f64]) -> (f64, Vec<f64>) {
        let mean = self.dot(v, &vec![1.0; v.len()]) / self.weight.iter().sum::<f64>();
        let slope = self.dot(&self.time, v) / self.dot(&self.time, &self.time);
        let rest = v.iter().zip(&self.time);
        (slope, rest.map(|(v, t)| v - mean - slope * t).collect())
    }

    /// How much of `shape` best fits `v`, and what that leaves of it.
    fn remove(&self, shape: &[f64], v: &[f64]) -> (f64, Vec<f64>) {
        let much = self.dot(shape, v) / self.dot(shape, shape);
        let left = v.iter().zip(shape).map(|(v, s)| v - much * s);
        (much, left.collect())
    }

    /// Whether `shapes`, none of them part of another, fit so much of `rest` that
    /// chance is a poor explanation, even with every coordinate of two objects to
    /// choose from. `freedom` is the number of frames they leave spare.
    fn shows(&self, shapes: &[Vec<f64>], rest: &[f64], freedom: usize) -> bool {
        const CLEAR: f64 = 4.0;
        // With fewer spare frames the shapes fit noise too well to judge.
        if freedom < MIN_FRAMES - 2 {
            return false;
        }
        let left = (shapes.iter()).fold(rest.to_vec(), |v, shape| self.remove(shape, &v).1);
        let missed = self.dot(&left, &left);
        let noise = (missed / freedom as f64).max(LEAST * LEAST);
        let explained = (self.dot(rest, rest) - missed) / shapes.len() as f64;
        (explained.max(0.0) / noise).sqrt() > CLEAR * small_sample_widening(freedom)
    }

    /// How much each value adds to a fit of `shape`.
    fn pull(&self, shape: &[f64]) -> Vec<f64> {
        let size = self.dot(shape, shape);
        let weighted = shape.iter().zip(&self.weight);
        weighted.map(|(s, w)| s * w / size).collect()
    }
}

/// The straight line through one coordinate or, given a time, how fast it changes
/// then.
fn line(times: &[f64], values: &[f64], mut sigma: Vec<f64>, at: Option<f64>) -> Line {
    // One point claiming perfection must not outweigh the rest.
    let mut sorted = sigma.clone();
    sorted.sort_by(f64::total_cmp);
    let least = (sorted[sorted.len() / 2] / 100.0).max(1e-12);
    for s in &mut sigma {
        *s = s.max(least);
    }
    let clock = Clock::new(times, &sigma);
    let power = |n: i32| -> Vec<f64> { clock.time.iter().map(|t| t.powi(n)).collect() };
    let (slope, rest) = clock.straighten(values);
    let (lag, curve) = clock.straighten(&power(2));
    let (bend, left) = clock.remove(&curve, &rest);
    let over = |v: Vec<f64>| v.iter().zip(&sigma).map(|(r, s)| r / s).collect();
    let steady = clock.pull(&clock.time);
    let Some(at) = at else {
        return Line {
            slope,
            changing: 0.0,
            pull: steady,
            bent: clock.shows(&[curve], &rest, times.len().saturating_sub(3)),
            miss: over(rest),
            unseen: 0.0,
            sigma,
            acceleration_error: 0.0,
        };
    };
    // How fast the curve climbs at that moment.
    let climb = 2.0 * (at - clock.middle) - lag;
    let freedom = times.len() - 3;
    let noise = (clock.dot(&left, &left) / freedom as f64).max(LEAST * LEAST);
    let variance = noise / clock.dot(&curve, &curve);
    let (share, unseen) = share_of_bend(bend, variance, freedom);
    let more = clock.pull(&curve);
    // Between them these two show a sudden stop, wherever in the span it comes.
    let (_, cubic) = clock.remove(&curve, &clock.straighten(&power(3)).1);
    let (_, quartic) = clock.remove(&curve, &clock.straighten(&power(4)).1);
    let (_, quartic) = clock.remove(&cubic, &quartic);
    let bent = clock.shows(&[cubic, quartic], &left, times.len().saturating_sub(5));
    Line {
        slope: slope + share * bend * climb,
        changing: 2.0 * share * bend,
        pull: (steady.iter().zip(more))
            .map(|(a, b)| a + share * climb * b)
            .collect(),
        bent,
        miss: over(left),
        unseen: unseen * climb * climb,
        sigma,
        acceleration_error: 2.0 * variance.sqrt(),
    }
}

/// How much of a measured bend to believe, and the variance of what is left out.
///
/// Friction is taken as an unknown of the usual size, so few frames that cannot
/// show it lean on that and many frames on what they show. A bend that is plainly
/// larger raises the size to allow for. All of it is gradual, because choosing
/// between a line and a curve would be an error of its own.
fn share_of_bend(bend: f64, variance: f64, freedom: usize) -> (f64, f64) {
    let clear = 3.0 * small_sample_widening(freedom);
    let beyond = (bend * bend - clear * clear * variance).max(0.0);
    let expected = (USUAL / 2.0).powi(2) + beyond;
    let share = expected / (expected + variance);
    (share, (1.0 - share).powi(2) * expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Cov2, Point};
    use crate::synth::Noise;

    fn rows(n: usize, mut place: impl FnMut(f64) -> [Point; 2]) -> Vec<Vec<Sample>> {
        let row = |i: usize| {
            let time = 600.0 + i as f64 / 30.0;
            let sample = |position| Sample {
                time,
                position,
                cov: Cov2::round(0.001),
            };
            place(i as f64 / 30.0).map(sample).to_vec()
        };
        (0..n).map(row).collect()
    }

    #[test]
    fn slopes_are_exact_late_in_a_video_and_never_perfect() {
        let exact = |t: f64| [Point::new(1.5 * t, 2.0 - t), Point::new(7.0, 0.25 * t)];
        let lines = fit_lines(&rows(8, exact), None);
        for (found, truth) in lines.slopes.iter().zip([1.5, -1.0, 0.0, 0.25]) {
            assert!((found - truth).abs() < 1e-9, "{found} for {truth}");
        }
        assert!((0..4).all(|k| lines.cov[(k, k)] > 0.0 && !lines.bent[k]));
    }

    #[test]
    fn a_shaken_camera_spoils_each_velocity_but_not_their_difference() {
        let mut rng = Noise::new(3);
        let shaken = rows(40, |t| {
            let shake = Point::new(rng.gaussian(), rng.gaussian()) * 0.01;
            let own = Point::new(rng.gaussian(), rng.gaussian()) * 0.0001;
            [
                Point::new(t, 0.0) + shake,
                Point::new(-t, 0.0) + shake + own,
            ]
        });
        let lines = fit_lines(&shaken, None);
        let c = &lines.cov;
        let apart = c[(0, 0)] + c[(2, 2)] - 2.0 * c[(0, 2)];
        assert!(apart < 1e-3 * c[(0, 0)], "{apart} beside {}", c[(0, 0)]);
    }

    #[test]
    fn steady_slowing_is_noticed_and_noise_is_not() {
        let mut rng = Noise::new(5);
        let mut flagged = [0, 0];
        for _ in 0..500 {
            let slowed = rows(20, |t| {
                let mut noisy = |x: f64| x + 0.001 * rng.gaussian();
                [
                    Point::new(noisy(t - 0.2 * t * t), noisy(0.0)),
                    Point::new(noisy(-t), noisy(0.0)),
                ]
            });
            let lines = fit_lines(&slowed, None);
            flagged[0] += u32::from(lines.bent[0]);
            flagged[1] += u32::from(lines.bent[1..].contains(&true));
        }
        assert!(flagged[0] > 495 && flagged[1] < 10, "{flagged:?}");
    }

    #[test]
    fn a_clear_bend_is_followed_to_the_moment_asked_for() {
        // Slows by 2 m/s^2 from 1.5 m/s.
        let slowing = |t: f64| [Point::new(1.5 * t - t * t, 0.0), Point::new(0.0, 0.1 * t)];
        let lines = fit_lines(&rows(12, slowing), Some(600.5));
        assert!((lines.slopes[0] - 0.5).abs() < 1e-3, "{}", lines.slopes[0]);
        assert!((lines.slopes[3] - 0.1).abs() < 1e-9);
        assert!((lines.changing[0] + 2.0).abs() < 0.01);
        assert_eq!(lines.bent, [false; 4]);
        // One that stops part way does not slow evenly.
        for stop in [0.15, 0.35, 0.5] {
            let stops = |t: f64| [Point::new((t - stop).min(0.0), 0.0), Point::default()];
            assert!(fit_lines(&rows(20, stops), Some(600.7)).bent[0], "{stop}");
        }
    }

    #[test]
    fn friction_too_slight_to_show_is_allowed_for() {
        // Five frames say nothing about it, so all of it stays in doubt.
        let (share, unseen) = share_of_bend(0.0, 10.0, 2);
        assert!(share < 0.001 && (unseen.sqrt() / (USUAL / 2.0) - 1.0).abs() < 0.001);
        // Many frames show it.
        let (share, unseen) = share_of_bend(0.05, 1e-8, 40);
        assert!(share > 0.999 && unseen < 1e-8);
    }
}
