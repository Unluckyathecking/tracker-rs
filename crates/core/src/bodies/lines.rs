//! Straight lines through several coordinates seen in the same frames.

use crate::geom::small_sample_widening;
use crate::kinematics::Sample;
use nalgebra::DMatrix;

/// Fewest frames that both give a velocity and show how noisy it is.
pub const MIN_FRAMES: usize = 5;

/// The least scatter to believe, as a fraction of the stated uncertainty. No
/// track is free of error, even one that never moves.
const LEAST: f64 = 0.1;

/// Velocities along x and y of each object in turn.
pub struct Lines {
    pub slopes: Vec<f64>,
    /// How the slopes err together. A shaken camera or a mistimed frame moves
    /// every coordinate at once, and that shows in the scatter about the lines.
    pub cov: DMatrix<f64>,
    /// Spare frames that the noise was judged from.
    pub freedom: usize,
    /// Whether each coordinate bends away from its line by more than noise.
    pub bent: Vec<bool>,
}

/// One coordinate and its line.
struct Line {
    slope: f64,
    /// How much each frame's position adds to the slope.
    pull: Vec<f64>,
    /// Stated uncertainty of each position.
    sigma: Vec<f64>,
    /// Distance of each point from the line, over its uncertainty.
    miss: Vec<f64>,
    bent: bool,
}

/// Fit a line to each coordinate of each object. A row holds one frame, with a
/// sample for each object. There must be at least [`MIN_FRAMES`] rows.
pub fn fit_lines(rows: &[Vec<Sample>]) -> Lines {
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
        line(&times, &values, sigma)
    };
    let lines: Vec<Line> = (0..rows[0].len())
        .flat_map(|body| [coordinate(body, false), coordinate(body, true)])
        .collect();
    let freedom = rows.len() - 2;
    let cov = DMatrix::from_fn(lines.len(), lines.len(), |a, b| {
        covariance(&lines[a], &lines[b], a == b, freedom)
    });
    Lines {
        slopes: lines.iter().map(|l| l.slope).collect(),
        cov,
        freedom,
        bent: lines.iter().map(|l| l.bent).collect(),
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

fn line(times: &[f64], values: &[f64], mut sigma: Vec<f64>) -> Line {
    // One point claiming perfection must not outweigh the rest.
    let mut sorted = sigma.clone();
    sorted.sort_by(f64::total_cmp);
    let least = (sorted[sorted.len() / 2] / 100.0).max(1e-12);
    for s in &mut sigma {
        *s = s.max(least);
    }
    let weight: Vec<f64> = sigma.iter().map(|s| s.powi(-2)).collect();
    let total: f64 = weight.iter().sum();
    let mean = |v: &[f64]| v.iter().zip(&weight).map(|(v, w)| v * w).sum::<f64>() / total;
    let dot = |a: &[f64], b: &[f64]| -> f64 {
        a.iter()
            .zip(b)
            .zip(&weight)
            .map(|((a, b), w)| a * b * w)
            .sum()
    };
    let from_mean = |v: &[f64]| {
        let mean = mean(v);
        v.iter().map(|v| v - mean).collect::<Vec<f64>>()
    };
    // What is left of `v` after taking out its best line in time.
    let time = from_mean(times);
    let spread = dot(&time, &time);
    let straightened = |v: &[f64]| {
        let v = from_mean(v);
        let slope = dot(&time, &v) / spread;
        let rest = v.iter().zip(&time).map(|(v, t)| v - slope * t).collect();
        (slope, rest)
    };
    let (slope, rest): (f64, Vec<f64>) = straightened(values);
    let square: Vec<f64> = time.iter().map(|t| t * t).collect();
    let (_, curve): (f64, Vec<f64>) = straightened(&square);
    let explained = dot(&curve, &rest).powi(2) / dot(&curve, &curve);
    Line {
        slope,
        bent: is_bent(explained, dot(&rest, &rest), times.len()),
        pull: time
            .iter()
            .zip(&weight)
            .map(|(t, w)| t * w / spread)
            .collect(),
        miss: rest.iter().zip(&sigma).map(|(r, s)| r / s).collect(),
        sigma,
    }
}

/// Whether a parabola fits so much better than a line that chance is a poor
/// explanation, even with every coordinate of two objects to choose from.
fn is_bent(explained: f64, chi2: f64, count: usize) -> bool {
    const CLEAR: f64 = 4.0;
    // With fewer frames a parabola fits noise too well to judge.
    if count < MIN_FRAMES + 1 {
        return false;
    }
    let freedom = count - 3;
    let noise = ((chi2 - explained) / freedom as f64).max(LEAST * LEAST);
    (explained / noise).sqrt() > CLEAR * small_sample_widening(freedom)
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
        let lines = fit_lines(&rows(8, exact));
        for (found, truth) in lines.slopes.iter().zip([1.5, -1.0, 0.0, 0.25]) {
            assert!((found - truth).abs() < 1e-9, "{found} for {truth}");
        }
        assert!((0..4).all(|k| lines.cov[(k, k)] > 0.0 && !lines.bent[k]));
    }

    #[test]
    fn a_shaken_camera_spoils_each_velocity_but_not_their_difference() {
        let mut rng = Noise::new(3);
        let lines = fit_lines(&rows(40, |t| {
            let shake = Point::new(rng.gaussian(), rng.gaussian()) * 0.01;
            let own = Point::new(rng.gaussian(), rng.gaussian()) * 0.0001;
            [
                Point::new(t, 0.0) + shake,
                Point::new(-t, 0.0) + shake + own,
            ]
        }));
        let c = &lines.cov;
        let apart = c[(0, 0)] + c[(2, 2)] - 2.0 * c[(0, 2)];
        assert!(apart < 1e-3 * c[(0, 0)], "{apart} beside {}", c[(0, 0)]);
    }

    #[test]
    fn steady_slowing_is_noticed_and_noise_is_not() {
        let mut rng = Noise::new(5);
        let mut flagged = [0, 0];
        for _ in 0..500 {
            let lines = fit_lines(&rows(20, |t| {
                let mut noisy = |x: f64| x + 0.001 * rng.gaussian();
                [
                    Point::new(noisy(t - 0.2 * t * t), noisy(0.0)),
                    Point::new(noisy(-t), noisy(0.0)),
                ]
            }));
            flagged[0] += u32::from(lines.bent[0]);
            flagged[1] += u32::from(lines.bent[1..].contains(&true));
        }
        assert!(flagged[0] > 495 && flagged[1] < 10, "{flagged:?}");
    }
}
