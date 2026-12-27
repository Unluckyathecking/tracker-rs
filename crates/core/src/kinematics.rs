//! Speed and acceleration from positions at uneven times.

use crate::geom::{Cov2, Measured, Point};
use nalgebra::{Matrix3, Vector3};
pub(crate) use noise::hidden_by;
use serde::{Deserialize, Serialize};
use spread::{Bends, Noise};
use std::ops::Range;

mod noise;
mod spread;

pub const MIN_WINDOW: usize = 3;
pub const MAX_WINDOW: usize = 31;
pub const DEFAULT_WINDOW: usize = 7;

/// Noise is judged from this many neighbours whatever the smoothing, so that the
/// misfit of a wide window is not mistaken for noise.
pub(crate) const NOISE_WINDOW: usize = 5;

/// One tracked position in world units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub time: f64,
    pub position: Point,
    pub cov: Cov2,
}

/// A measured vector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vector {
    pub x: Measured,
    pub y: Measured,
}

impl Vector {
    /// Length of the vector, ignoring any correlation between its parts.
    pub fn magnitude(self) -> Measured {
        let r = self.x.value.hypot(self.y.value);
        let sigma = if r > 0.0 {
            (self.x.value * self.x.sigma).hypot(self.y.value * self.y.sigma) / r
        } else {
            self.x.sigma.hypot(self.y.sigma)
        };
        Measured::new(r, sigma)
    }
}

/// Motion at one tracked point. Fewer than three points give no derivatives.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub time: f64,
    /// The position as measured, not smoothed.
    pub position: Vector,
    pub velocity: Option<Vector>,
    pub acceleration: Option<Vector>,
}

/// Fit a quadratic through the `window` points nearest each sample, using their
/// real times (Savitzky and Golay 1964, without their even spacing).
///
/// Samples must be in time order with no repeats. Any that are not finite are
/// left out of the result. The stated uncertainties of
/// the positions set their relative weights; the noise level comes from the scatter
/// about the fits when there are enough points to judge it. Before and after a sudden
/// change, such as a bounce or letting go, each part's scatter sets the uncertainty of
/// its own positions, if there are at least five points on each side.
///
/// The uncertainties of speed and acceleration also allow for errors that go together
/// in neighbouring frames, and for motion that bends more than the window can follow.
/// They are still too small where the points don't show what happened, as these trials of
/// 95 % intervals found:
/// - Within half a window of a bounce or a knock, no smooth curve is right. They held the
///   speed 33 to 43 % of the time and the acceleration 14 to 25 %.
/// - Quick changes that aren't as sharp: a cart let go at 30 frames a second (78 and
///   55 %), a ball caught over 0.1 s (54 and 17 %), a spring that takes 0.2 s for each
///   swing, or a picture that the video shows twice.
/// - Fewer than 30 points, or parts that short between gaps, whose errors go together: 79
///   and 84 % for 20 points with a link of 0.45 between neighbours, and 78 and 84 % for
///   three parts of 14.
/// - Fewer than ten points, also between two gaps, or fewer than twelve to a swing in a
///   short run, don't show enough of a bend.
pub fn differentiate(samples: &[Sample], window: usize) -> Vec<State> {
    differentiate_runs(&[samples], window).concat()
}

/// As [`differentiate`], for an object followed from several clicks. The points of a
/// run share the error of its click, so there can be a small step between one run
/// and the next, and no window reaches across. The noise level is judged from all
/// the runs together, since a short one says too little about its own.
///
/// Gives the states of each run in turn.
pub fn differentiate_runs<R: AsRef<[Sample]>>(runs: &[R], window: usize) -> Vec<Vec<State>> {
    Track::new(runs, &[], window, Errors::All).states()
}

/// How much of the error of one followed place the next one is taken to keep. Links seen in
/// made-up clips, plain and compressed, were 0 to 0.86. A short clip doesn't show its own.
///
/// In trials with 9 to 150 frames, all links up to this and errors that turn with a ball,
/// 95 % intervals for places, speeds and curves held 94 to 100 % of the time. For errors
/// that are really separate they are up to four times too wide.
///
/// This does not cover a spot on a ball that turns slowly, if it lies further from the
/// middle than the scatter, such as half a pixel. It moves as smoothly as the ball does, so
/// nothing in the places shows it. Intervals then held as little as 15 % of the time.
pub const FOLLOWED_LINK: f64 = 0.85;

/// As [`differentiate_runs`], for places that were followed from picture to picture. The
/// uncertainties of speed and acceleration allow for [`FOLLOWED_LINK`]. Those of places are
/// only their own scatter, to be multiplied by [`place_widening`].
pub(crate) fn differentiate_followed<R: AsRef<[Sample]>>(
    runs: &[R],
    window: usize,
) -> Vec<Vec<State>> {
    Track::new(runs, &[], window, Errors::Followed).states()
}

/// How much further off a followed place may be than its scatter shows, because its
/// neighbours are off with it.
pub fn place_widening() -> f64 {
    hidden_by(FOLLOWED_LINK)
}

/// As [`differentiate`], but the uncertainties of speed and acceleration are only for the
/// scatter of the points. What smoothing hides is not random, so it must not be taken for
/// noise.
pub(crate) fn differentiate_with_scatter(samples: &[Sample], window: usize) -> Vec<State> {
    Track::new(&[samples], &[], window, Errors::Scatter)
        .states()
        .concat()
}

/// As [`differentiate_runs`], with no uncertainties at all, which are most of the work. For
/// what comes out if the same places are moved a little.
pub(crate) fn differentiate_values<R: AsRef<[Sample]>>(
    runs: &[R],
    window: usize,
) -> Vec<Vec<State>> {
    let window = window.clamp(MIN_WINDOW, MAX_WINDOW);
    let runs = usable(runs);
    let axis = |value: fn(&Sample) -> (f64, f64)| -> Vec<Vec<Derivatives>> {
        let values = |points: &Vec<Datum>| {
            let mut all = derivatives(points, window, |_| Some([0.0; 2]));
            let values = all.iter_mut().flatten().flatten();
            values.for_each(|value| value.sigma = 0.0);
            all
        };
        data(&runs, value).iter().map(values).collect()
    };
    let x = axis(|s| (s.position.x, s.cov.sigma_x()));
    let y = axis(|s| (s.position.y, s.cov.sigma_y()));
    joined(&runs, &x, &y)
}

/// Which errors the uncertainties of speeds and accelerations are for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Errors {
    All,
    /// All, with a link that need not show.
    Followed,
    Scatter,
}

/// Place, speed and acceleration on a side of a bounce, at any time near it.
pub(crate) type Moment = [Vector; 3];

/// The runs of one object, ready to give its motion.
pub(crate) struct Track {
    runs: Vec<Vec<Sample>>,
    x: Axis,
    y: Axis,
}

impl Track {
    /// `changed` holds the places of the runs that begin after a known sudden change, such as
    /// a bounce, so that each side is judged by its own scatter.
    pub(crate) fn new<R: AsRef<[Sample]>>(
        runs: &[R],
        changed: &[usize],
        window: usize,
        errors: Errors,
    ) -> Self {
        let window = window.clamp(MIN_WINDOW, MAX_WINDOW);
        let runs = usable(runs);
        let axis =
            |value: fn(&Sample) -> (f64, f64)| Axis::new(&runs, changed, window, errors, value);
        Self {
            x: axis(|s| (s.position.x, s.cov.sigma_x())),
            y: axis(|s| (s.position.y, s.cov.sigma_y())),
            runs,
        }
    }

    /// The states of each run in turn.
    pub(crate) fn states(&self) -> Vec<Vec<State>> {
        joined(&self.runs, &self.x.derivatives(), &self.y.derivatives())
    }

    /// The motion of a run just before its first point or just after its last, by the curve
    /// through the points at that end. All of it is smoothed, the place too. None if the run
    /// has fewer than three points, or if they last for less time than there is to bridge.
    pub(crate) fn beyond(&self, run: usize, time: f64) -> Option<Moment> {
        let (x, y) = (self.x.beyond(run, time)?, self.y.beyond(run, time)?);
        Some([0, 1, 2].map(|k| Vector { x: x[k], y: y[k] }))
    }
}

fn usable<R: AsRef<[Sample]>>(runs: &[R]) -> Vec<Vec<Sample>> {
    runs.iter()
        .map(|run| run.as_ref().iter().copied().filter(is_usable).collect())
        .collect()
}

/// The states of each run from what was found along both axes.
fn joined(
    runs: &[Vec<Sample>],
    xs: &[Vec<Derivatives>],
    ys: &[Vec<Derivatives>],
) -> Vec<Vec<State>> {
    let pair = |x: Option<Measured>, y: Option<Measured>| Some(Vector { x: x?, y: y? });
    let state = |(s, (x, y)): (&Sample, (&Derivatives, &Derivatives))| State {
        time: s.time,
        position: pair(x[0], y[0]).unwrap_or_default(),
        velocity: pair(x[1], y[1]),
        acceleration: pair(x[2], y[2]),
    };
    runs.iter()
        .zip(xs.iter().zip(ys))
        .map(|(run, (x, y))| run.iter().zip(x.iter().zip(y)).map(state).collect())
        .collect()
}

/// Whether [`differentiate`] keeps a sample.
pub(crate) fn is_usable(s: &Sample) -> bool {
    let c = s.cov;
    s.time.is_finite() && s.position.is_finite() && (c.xx + c.xy.abs() + c.yy).is_finite()
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

#[derive(Clone, Copy)]
struct Datum {
    time: f64,
    value: f64,
    sigma: f64,
    /// Real scatter over the stated.
    noise: f64,
}

struct Quadratic {
    /// Value, slope and second derivative at the asked time.
    derivatives: [f64; 3],
    chi2: f64,
}

/// Value, slope and second derivative at one point.
type Derivatives = [Option<Measured>; 3];

/// The runs along one axis, each point with the error that it states.
fn data(runs: &[Vec<Sample>], value: impl Fn(&Sample) -> (f64, f64)) -> Vec<Vec<Datum>> {
    let least = least_sigma(runs.iter().flatten().map(&value));
    let datum = |s: &Sample| {
        let (value, sigma) = value(s);
        Datum {
            time: s.time,
            value,
            sigma: sigma.max(least),
            noise: 1.0,
        }
    };
    runs.iter()
        .map(|run| run.iter().map(datum).collect())
        .collect()
}

/// The runs along one axis, with how far their places may be off.
struct Axis {
    runs: Vec<Vec<Datum>>,
    spread: Noise,
    assumed: Option<Noise>,
    window: usize,
    errors: Errors,
}

impl Axis {
    fn new(
        runs: &[Vec<Sample>],
        changed: &[usize],
        window: usize,
        errors: Errors,
        value: impl Fn(&Sample) -> (f64, f64),
    ) -> Self {
        let runs = data(runs, value);
        let levels = noise::levels(&runs, |run| changed.contains(&run));
        let runs: Vec<Vec<Datum>> = runs
            .into_iter()
            .zip(levels)
            .map(|(run, levels)| {
                let with = |(datum, noise)| Datum { noise, ..datum };
                run.into_iter().zip(levels).map(with).collect()
            })
            .collect();
        let spread = match errors {
            Errors::All | Errors::Followed => Noise::judge(&runs),
            // Stretches would take a tight turn for noise.
            Errors::Scatter => Noise::separate(&runs),
        };
        let assumed = (errors == Errors::Followed).then(|| spread.at_least(FOLLOWED_LINK));
        Self {
            runs,
            spread,
            assumed,
            window,
            errors,
        }
    }

    fn bends<'a>(&'a self, points: &'a [Datum]) -> Bends<'a> {
        Bends::new(
            points,
            self.window,
            &self.spread,
            self.assumed.as_ref(),
            self.errors,
        )
    }

    fn derivatives(&self) -> Vec<Vec<Derivatives>> {
        self.runs
            .iter()
            .map(|points| {
                let bends = self.bends(points);
                derivatives(points, self.window, |i| bends.sigmas(i))
            })
            .collect()
    }

    /// See [`Track::beyond`].
    fn beyond(&self, run: usize, time: f64) -> Option<[Measured; 3]> {
        let points = &self.runs[run];
        let (first, last) = (points.first()?, points.last()?);
        let i = if time <= first.time {
            0
        } else {
            points.len() - 1
        };
        let used = nearest(points, i, self.window);
        let lasts = used[used.len() - 1].time - used[0].time;
        let away = (first.time - time).max(time - last.time);
        if away > lasts {
            return None;
        }
        let fit = quadratic(used, time)?;
        // The bends near the end are enough, and a long run has many.
        let near = 4 * MAX_WINDOW;
        let (from, to) = (i.saturating_sub(near), (i + near).min(points.len()));
        let bends = self.bends(&points[from..to]);
        let sigmas = bends.sigmas_at(i - from, time, [0, 1, 2])?;
        Some([0, 1, 2].map(|k| Measured::new(fit.derivatives[k], sigmas[k])))
    }
}

/// One point claiming perfection must not outweigh the rest. Lengths may be in any
/// unit, so what is small has to be judged from the points themselves.
fn least_sigma(points: impl Iterator<Item = (f64, f64)>) -> f64 {
    const ROUNDING: f64 = 1e-12;
    let (values, sigmas): (Vec<f64>, Vec<f64>) = points.unzip();
    let typical = median(sigmas);
    let largest = values.iter().fold(0.0, |most: f64, v| most.max(v.abs()));
    if typical > 0.0 {
        typical / 100.0
    } else if largest > 0.0 {
        ROUNDING * largest
    } else {
        ROUNDING
    }
}

/// `sigmas` are those of the speed and the acceleration at a point.
fn derivatives(
    points: &[Datum],
    window: usize,
    sigmas: impl Fn(usize) -> Option<[f64; 2]>,
) -> Vec<Derivatives> {
    (0..points.len())
        .map(|i| {
            let here = Measured::new(points[i].value, points[i].sigma * points[i].noise);
            let fit = quadratic(nearest(points, i, window), points[i].time);
            let sigmas = sigmas(i);
            let smoothed = |k: usize| {
                let (fit, sigmas) = (fit.as_ref()?, sigmas?);
                Some(Measured::new(fit.derivatives[k], sigmas[k - 1]))
            };
            [Some(here), smoothed(1), smoothed(2)]
        })
        .collect()
}

/// The `window` samples closest in time to sample `i`, which need not lie evenly
/// about it beside a gap or at the ends.
fn nearest(points: &[Datum], i: usize, window: usize) -> &[Datum] {
    &points[nearest_range(points, i, window)]
}

fn nearest_range(points: &[Datum], i: usize, window: usize) -> Range<usize> {
    let (mut lo, mut hi) = (i, i + 1);
    let away = |k: usize| (points[k].time - points[i].time).abs();
    while hi - lo < window.min(points.len()) {
        if hi == points.len() || (lo > 0 && away(lo - 1) <= away(hi)) {
            lo -= 1;
        } else {
            hi += 1;
        }
    }
    lo..hi
}

fn quadratic(points: &[Datum], at: f64) -> Option<Quadratic> {
    if points.len() < 3 {
        return None;
    }
    // Work in units of the window so the matrix is well scaled.
    let unit = points
        .iter()
        .map(|p| (p.time - at).abs())
        .fold(0.0, f64::max);
    if unit <= 0.0 {
        return None;
    }
    let row = |p: &Datum| {
        let u = (p.time - at) / unit;
        Vector3::new(1.0, u, u * u)
    };
    let base = points[0].value;
    let (mut normal, mut right) = (Matrix3::zeros(), Vector3::zeros());
    for p in points {
        let (r, w) = (row(p), p.sigma.powi(-2));
        normal += r * r.transpose() * w;
        right += r * ((p.value - base) * w);
    }
    let cov = normal.try_inverse()?;
    let c = cov * right;
    let chi2 = points
        .iter()
        .map(|p| ((p.value - base - row(p).dot(&c)) / p.sigma).powi(2))
        .sum();
    let to_real = [1.0, 1.0 / unit, 2.0 / (unit * unit)];
    let derivatives = [0, 1, 2].map(|k| {
        let offset = if k == 0 { base } else { 0.0 };
        offset + c[k] * to_real[k]
    });
    Some(Quadratic { derivatives, chi2 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    const G: f64 = -9.81;

    fn throw(time: f64) -> Point {
        Point::new(1.5 * time, 0.2 + 4.0 * time + G * time * time / 2.0)
    }

    /// Frame times that wander, with one frame missing.
    fn uneven_times(n: usize, rng: &mut Noise) -> Vec<f64> {
        (0..n)
            .filter(|i| *i != n / 2)
            .map(|i| (i as f64 + 0.3 * rng.uniform()) / 30.0)
            .collect()
    }

    fn sample(time: f64, position: Point, sigma: f64) -> Sample {
        Sample {
            time,
            position,
            cov: Cov2::round(sigma),
        }
    }

    #[test]
    fn a_throw_is_exact_at_uneven_times() {
        let mut rng = Noise::new(1);
        let samples: Vec<Sample> = uneven_times(30, &mut rng)
            .iter()
            .map(|t| sample(*t, throw(*t), 0.001))
            .collect();
        for window in [3, 4, 7, 15] {
            for (s, state) in samples.iter().zip(differentiate(&samples, window)) {
                let (v, a) = (state.velocity.unwrap(), state.acceleration.unwrap());
                assert!((v.y.value - (4.0 + G * s.time)).abs() < 1e-8);
                assert!((v.x.value - 1.5).abs() < 1e-8);
                assert!((a.y.value - G).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn stated_95_percent_intervals_hold_the_truth() {
        let mut rng = Noise::new(7);
        let (mut inside, mut total) = ([0u32; 3], 0u32);
        for _ in 0..300 {
            // The stated sigma is wrong by a factor of two on purpose.
            let samples: Vec<Sample> = uneven_times(30, &mut rng)
                .iter()
                .map(|t| {
                    let error = Point::new(rng.gaussian(), rng.gaussian()) * 0.002;
                    sample(*t, throw(*t) + error, 0.001)
                })
                .collect();
            for state in differentiate(&samples, 7) {
                let t = state.time;
                let truth = [throw(t).y, 4.0 + G * t, G];
                let found = [
                    state.position.y,
                    state.velocity.unwrap().y,
                    state.acceleration.unwrap().y,
                ];
                for k in 0..3 {
                    inside[k] +=
                        u32::from((found[k].value - truth[k]).abs() < 1.96 * found[k].sigma);
                }
                total += 1;
            }
        }
        for (k, name) in ["position", "speed", "acceleration"].iter().enumerate() {
            let coverage = f64::from(inside[k]) / f64::from(total);
            println!("PASSMARK coverage of {name}: {:.1} %", 100.0 * coverage);
            assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
        }
    }

    #[test]
    fn short_tracks_do_not_invent_derivatives() {
        assert!(differentiate(&[], 7).is_empty());
        let two = [sample(0.0, throw(0.0), 0.1), sample(0.1, throw(0.1), 0.1)];
        let states = differentiate(&two, 7);
        assert_eq!(states.len(), 2);
        assert!(states[0].velocity.is_none() && states[0].acceleration.is_none());
        assert_eq!(states[1].position.x.value, 0.15000000000000002);
    }

    #[test]
    fn a_short_noisy_track_still_widens_its_bars() {
        let mut rng = Noise::new(11);
        let (mut inside, mut total) = (0u32, 0u32);
        for _ in 0..500 {
            let samples: Vec<Sample> = (0..7)
                .map(|i| {
                    let t = f64::from(i) / 30.0;
                    let error = Point::new(rng.gaussian(), rng.gaussian()) * 0.004;
                    sample(t, throw(t) + error, 0.001)
                })
                .collect();
            // The window is longer than the track.
            for s in differentiate(&samples, 9) {
                let speed = s.velocity.unwrap().y;
                inside += u32::from((speed.value - 4.0 - G * s.time).abs() < 1.96 * speed.sigma);
                total += 1;
            }
        }
        let coverage = f64::from(inside) / f64::from(total);
        println!(
            "PASSMARK coverage of speed over 7 points: {:.1} %",
            100.0 * coverage
        );
        assert!((0.90..=0.98).contains(&coverage), "{coverage}");
    }

    #[test]
    fn a_gap_neither_bends_nor_blurs_its_neighbours() {
        let turn = std::f64::consts::TAU;
        let whole: Vec<Sample> = (0..90)
            .map(|i| {
                let t = f64::from(i) / 30.0;
                sample(t, Point::new((turn * t).sin(), 0.0), 1e-3)
            })
            .collect();
        let samples = [&whole[..40], &whole[55..]].concat();
        let usual = differentiate(&whole, 7)[0].position.x.sigma;
        for s in differentiate(&samples, 7) {
            let truth = turn * (turn * s.time).cos();
            let speed = s.velocity.unwrap().x.value;
            // No worse than at the end of a track, where points lie on one side too.
            assert!(
                (speed - truth).abs() < 0.9,
                "{speed} for {truth} at {}",
                s.time
            );
            assert!(s.position.x.sigma < 1.2 * usual);
        }
    }

    #[test]
    fn the_unit_of_length_makes_no_difference() {
        let mut rng = Noise::new(13);
        let noisy: Vec<(f64, Point)> = uneven_times(20, &mut rng)
            .iter()
            .map(|t| {
                let error = Point::new(rng.gaussian(), rng.gaussian()) * 0.002;
                (*t, throw(*t) + error)
            })
            .collect();
        let found = |unit: f64| {
            let samples: Vec<Sample> = noisy
                .iter()
                .map(|(t, place)| sample(*t, *place * unit, 0.001 * unit))
                .collect();
            differentiate(&samples, 7)[9].acceleration.unwrap().y
        };
        let usual = found(1.0);
        // Atoms, and planets.
        for unit in [1e-12, 1e12] {
            let (value, sigma) = (found(unit).value / unit, found(unit).sigma / unit);
            assert!(
                (value / usual.value - 1.0).abs() < 1e-6,
                "{value} {usual:?}"
            );
            assert!(
                (sigma / usual.sigma - 1.0).abs() < 1e-6,
                "{sigma} {usual:?}"
            );
        }
    }

    #[test]
    fn runs_with_steps_between_them_are_as_good_as_one() {
        let step = Point::new(3.0, -2.0);
        let run = |from: i32, to: i32, step: Point| -> Vec<Sample> {
            let at = |i| f64::from(i) / 30.0;
            (from..to)
                .map(|i| sample(at(i), throw(at(i)) + step, 0.001))
                .collect()
        };
        let runs = [
            run(0, 12, Point::default()),
            run(12, 16, step),
            run(16, 18, step),
        ];
        let states = differentiate_runs(&runs, 7);
        assert_eq!(states.iter().map(Vec::len).collect::<Vec<_>>(), [12, 4, 2]);
        for state in states[..2].concat() {
            assert!((state.velocity.unwrap().y.value - (4.0 + G * state.time)).abs() < 1e-8);
            assert!((state.acceleration.unwrap().y.value - G).abs() < 1e-6);
        }
        assert!(states[2].iter().all(|s| s.velocity.is_none()));
    }

    #[test]
    fn broken_samples_are_left_out() {
        let mut samples: Vec<Sample> = (0..20)
            .map(|i| sample(f64::from(i) / 30.0, throw(f64::from(i) / 30.0), 0.001))
            .collect();
        samples[4].position.y = f64::NAN;
        samples[9].cov.xx = f64::NAN;
        samples[12].cov = Cov2::default();
        let states = differentiate(&samples, 7);
        assert_eq!(states.len(), 18);
        assert!(states.iter().all(|s| {
            let a = s.acceleration.unwrap().y;
            (a.value - G).abs() < 1e-3 && a.sigma > 0.0 && a.sigma.is_finite()
        }));
    }

    #[test]
    fn magnitude_carries_its_uncertainty() {
        let v = Vector {
            x: Measured::new(3.0, 0.1),
            y: Measured::new(4.0, 0.1),
        };
        assert!((v.magnitude().value - 5.0).abs() < 1e-12);
        assert!((v.magnitude().sigma - 0.1).abs() < 1e-12);
    }
}
