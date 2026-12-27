//! Estimate where an object was in frames where it was not found.
//!
//! A smooth curve is put through the measured points on both sides of a gap. An
//! estimate is never a measurement: it has its own type, which nothing that fits,
//! differentiates or averages accepts.

mod curve;

use crate::geom::{Cov2, Point, small_sample_widening};
use crate::kinematics::Sample;
use curve::{Break, Chance, Curve, SURELY, Seen, observed, usual_noise};
use thiserror::Error;

/// Fewest measured points on each side of a gap. Two more than a cubic needs.
pub const LEAST_SIDE: usize = 6;

/// Points to use on each side of a short gap, if they are smooth enough.
const USUAL_SIDE: usize = 12;

/// The most a curve may bend: the highest power of time allowed in it.
const MAX_DEGREE: usize = 8;

/// An estimated position between measured ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filled {
    pub time: f64,
    pub position: Point,
    /// Scaled so that 1.96 standard deviations make a 95 % interval. It covers
    /// the noise of the points beside the gap and how freely a smooth motion
    /// could curve inside it. It does not cover something happening in the gap
    /// that leaves no trace on either side.
    pub cov: Cov2,
}

/// A run of missing times with no measured point between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub times: Vec<f64>,
    pub outcome: Outcome,
}

/// What came of trying to fill a gap.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Had the object stopped or turned back in the gap, it would nearly always
    /// have been noticed. So would losing or gaining half its speed at once, unless
    /// it was swinging or on a spring.
    ///
    /// Looking only along the direction of travel misses many glancing hits. In made-up
    /// straight runs with 1 to 8 frames missing, a turn of 30° went without a warning in
    /// up to about 1 in 5, and one of 15° in up to about 7 in 10. Turns of 60° were
    /// nearly always noticed.
    Filled(Filling),
    /// The points are too rough to say even that, or hint at a sudden change, so
    /// the estimates may be far out.
    /// Show the [`note`](Self::note) wherever they are shown.
    Doubtful(Filling),
    /// It would not be safe to give any estimates.
    Refused(GapError),
}

impl Outcome {
    /// What a person looking at the gap needs to be told, if anything.
    pub fn note(&self) -> Option<String> {
        match self {
            Self::Filled(_) => None,
            Self::Doubtful(_) => Some(
                "A bounce or a collision here could have been missed. The points beside this gap \
                 are too rough to show whether the object suddenly changed speed or turned back \
                 while it was out of sight, so the filled points are only a guess."
                    .into(),
            ),
            Self::Refused(why) => Some(why.to_string()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Filling {
    /// One for each missing time.
    pub points: Vec<Filled>,
    /// The largest sudden change of velocity that the points leave room for. One
    /// up to this size could have been smoothed over, leaving errors well outside
    /// the stated uncertainty.
    pub unnoticed: f64,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum GapError {
    #[error("The object was seen on only one side of this gap, so it was not filled.")]
    OneSided,
    #[error(
        "Filling a gap needs at least {} measured points on each side of it. \
         Place the missing points by hand, or leave the gap.",
        LEAST_SIDE
    )]
    TooFewPoints,
    #[error(
        "The points right beside this gap do not lie on a smooth curve, so it was not \
         filled. The object may have been hit there, or some points may be a little off. \
         Place the missing points by hand instead."
    )]
    Uneven,
    #[error(
        "The motion before this gap does not join smoothly to the motion after it. There may \
         have been a bounce or a push while the object was out of sight, so the gap was not \
         filled. Place the points by hand instead."
    )]
    Changed,
    #[error(
        "This gap is too long for how quickly the motion changes, so it was not filled. \
         Place the missing points by hand, or leave the gap."
    )]
    TooLong,
}

/// Estimate the position at each of the `missing` times.
///
/// Samples and missing times must be in time order. Samples that are not finite
/// are left out, as are missing times that were measured after all. Only measured
/// samples should be given, never points filled earlier.
pub fn fill(samples: &[Sample], missing: &[f64]) -> Vec<Gap> {
    let seen = observed(samples);
    let noise = usual_noise(&seen, LEAST_SIDE);
    let mut gaps: Vec<(usize, Vec<f64>)> = Vec::new();
    for time in missing.iter().filter(|t| t.is_finite()) {
        let next = seen.partition_point(|s| s.time < *time);
        if seen.get(next).is_some_and(|s| s.time == *time) {
            continue;
        }
        match gaps.last_mut() {
            Some((at, times)) if *at == next => times.push(*time),
            _ => gaps.push((next, vec![*time])),
        }
    }
    gaps.into_iter()
        .map(|(next, times)| Gap {
            outcome: fill_one(&seen[..next], &seen[next..], noise, &times)
                .unwrap_or_else(Outcome::Refused),
            times,
        })
        .collect()
}

fn fill_one(
    before: &[Seen],
    after: &[Seen],
    noise: Option<f64>,
    times: &[f64],
) -> Result<Outcome, GapError> {
    let (Some(last), Some(first)) = (before.last(), after.first()) else {
        return Err(GapError::OneSided);
    };
    let (from, to) = (last.time, first.time);
    let noise = noise.ok_or(GapError::TooFewPoints)?;
    // Beside a long gap, points as far off as the gap is long still help.
    let within = |s: &&Seen| s.time >= from - (to - from) && s.time <= to + (to - from);
    let reach = |side: &[Seen]| side.iter().filter(within).count().max(USUAL_SIDE);
    let early = side(reach(before), noise, |n| {
        before.len().checked_sub(n).map(|skip| &before[skip..])
    })?;
    let late = side(reach(after), noise, |n| after.get(..n))?;
    // Nearby points may be rougher than the track as a whole.
    let noise = noise.max(Curve::pooled_noise(&early.changing, &late.changing));
    if !joins(&early, &late, from, to, noise) {
        return Err(GapError::Changed);
    }
    if early.is_outlasted_by(to - from) || late.is_outlasted_by(to - from) {
        return Err(GapError::TooLong);
    }
    fill_between(&early, &late, (from, to), noise, times)
}

/// Estimate the missing positions from two sides that seem to join, and judge
/// whether something sudden could have happened between them.
fn fill_between(
    early: &Side,
    late: &Side,
    (from, to): (f64, f64),
    noise: f64,
    times: &[f64],
) -> Result<Outcome, GapError> {
    let points = [early.points, late.points].concat();
    let (plain, whole) = simplest(&points, noise).ok_or(GapError::TooLong)?;
    // If a sudden change somewhere in the gap explains the points far better than
    // a smooth curve does, there probably was one.
    let middle = (from + to) / 2.0;
    let broken = plain
        .broken(&points, middle, Break::PlaceAndVelocity)
        .ok_or(GapError::TooLong)?;
    if plain.needs(&broken, noise, Chance::OneIn1000) {
        return Err(GapError::Changed);
    }
    // Stopping dead changes the velocity by as much as the speed, and turning back
    // by more.
    let speed = speed(&early.points[early.points.len() - LEAST_SIDE..])
        .max(speed(&late.points[..LEAST_SIDE]));
    let paused = plain
        .broken(&points, middle, Break::Place)
        .ok_or(GapError::TooLong)?;
    let heading = plain.sum(middle, [0.0, 1.0, 0.0, 0.0]).0;
    let is_doubtful = plain.needs(&broken, noise, Chance::OneIn100)
        || has_fallen_behind(&paused, heading, noise)
        || broken.largest_kick(noise) > speed
        || !(early.is_swinging(noise) && late.is_swinging(noise))
            && could_have_collided(&broken, heading, speed, noise);
    let filling = Filling {
        points: estimates(&whole, times),
        unnoticed: broken.largest_kick(noise),
    };
    Ok(if is_doubtful {
        Outcome::Doubtful(filling)
    } else {
        Outcome::Filled(filling)
    })
}

/// Read the curve off at each time.
fn estimates(whole: &Curve, times: &[f64]) -> Vec<Filled> {
    let widening = small_sample_widening(whole.freedom()).powi(2);
    times
        .iter()
        .map(|time| {
            let (position, share) = whole.sum(*time, [1.0, 0.0, 0.0, 0.0]);
            let k = share * widening;
            Filled {
                time: *time,
                position,
                cov: whole.scatter().through([[k.sqrt(), 0.0], [0.0, k.sqrt()]]),
            }
        })
        .collect()
}

/// Whether the object came out of the gap further behind than noise would put it
/// more than 1 time in 100. A pause changes only the place, so it shows best when
/// nothing else may change.
fn has_fallen_behind(paused: &Curve, heading: Point, noise: f64) -> bool {
    const RARELY: f64 = 2.33;
    let (ahead, sigma) = paused.jump_along(heading, noise);
    -ahead > RARELY * sigma
}

/// Whether the points leave room for a collision on a track. Sticking to an equal
/// trolley at rest takes away half the speed, but only along the way it was going.
/// This is not asked of something swinging on both sides, or so many of its gaps
/// would come with a warning that nobody would heed one.
fn could_have_collided(broken: &Curve, heading: Point, speed: f64, noise: f64) -> bool {
    let (change, sigma) = broken.jump_along(heading, noise);
    change.abs() + SURELY * sigma > speed / 2.0
}

/// How fast an object got from the first of these points to the last.
fn speed(points: &[Seen]) -> f64 {
    let (first, last) = (points[0], points[points.len() - 1]);
    first.position.distance(last.position) / (last.time - first.time)
}

/// The measured points used on one side of a gap.
struct Side<'a> {
    points: &'a [Seen],
    /// With steady acceleration, and with acceleration changing steadily.
    steady: Curve,
    changing: Curve,
    /// The curve trusted at the edge of the gap.
    edge: Curve,
    /// Whether more points were at hand but bent too much to be used.
    cut: bool,
}

impl Side<'_> {
    /// Whether the motion turns too quickly for a gap this long. If one cubic
    /// stops following it after a certain time beside the gap, a gap longer than
    /// that hides more than the points can tell.
    fn is_outlasted_by(&self, gap: f64) -> bool {
        let span = self.points[self.points.len() - 1].time - self.points[0].time;
        self.cut && gap > span
    }

    /// Whether the acceleration clearly changes, as it does on a spring or a string.
    /// A trolley's is steady except in a collision.
    fn is_swinging(&self, noise: f64) -> bool {
        self.steady.needs(&self.changing, noise, Chance::OneIn1000)
    }

    /// How fast the acceleration changes, or zero if that is lost in the noise.
    fn jerk(&self, noise: f64) -> f64 {
        if self.steady.needs(&self.changing, noise, Chance::OneIn10) {
            let end = self.points[0].time;
            self.changing.sum(end, [0.0, 0.0, 0.0, 1.0]).0.length()
        } else {
            0.0
        }
    }
}

/// The longest run of points beside the gap, up to `most`, that is smooth enough
/// for one cubic. `nearest(n)` gives the `n` points closest to the gap.
fn side<'a>(
    most: usize,
    noise: f64,
    nearest: impl Fn(usize) -> Option<&'a [Seen]>,
) -> Result<Side<'a>, GapError> {
    /// From this many points on, a side is long enough to hide a slight bend
    /// that would throw a cubic off at its end, so it gets a power of time to
    /// spare. On fewer, the spare one would only blur a real change.
    const LONG: usize = 9;
    nearest(LEAST_SIDE).ok_or(GapError::TooFewPoints)?;
    (LEAST_SIDE..=most)
        .rev()
        .find_map(|n| {
            let points = nearest(n)?;
            let changing = Curve::through(points, 3)?;
            (!changing.is_too_rough(noise)).then_some(Side {
                points,
                steady: Curve::through(points, 2)?,
                changing,
                edge: Curve::through(points, if n < LONG { 3 } else { 4 })?,
                cut: n < most && nearest(n + 1).is_some(),
            })
        })
        .ok_or(GapError::Uneven)
}

/// Whether a smooth motion could lead from one side of the gap to the other.
///
/// The change of velocity across the gap must be what the accelerations at its
/// two ends would give, and the distance covered what the velocities and
/// accelerations would give (the trapezium rule, and its correction by Euler and
/// Maclaurin). A smooth motion misses these only by a fraction of how fast its
/// acceleration is seen to change. A bounce misses them by its whole kick.
fn joins(early: &Side, late: &Side, from: f64, to: f64, noise: f64) -> bool {
    /// How many standard deviations of noise to allow.
    const DOUBT: f64 = 3.0;
    let gap = to - from;
    let jerk = early.jerk(noise).max(late.jerk(noise));
    // For a swing of up to half a turn the misses are at most 0.2 and 0.02 of the
    // jerk times the gap, or its square. These leave a margin of over two.
    let tests = [
        (
            [0.0, -1.0 / gap, -0.5, 0.0],
            [0.0, 1.0 / gap, -0.5, 0.0],
            jerk * gap / 2.0,
        ),
        (
            [-1.0 / gap, -0.5, -gap / 12.0, 0.0],
            [1.0 / gap, -0.5, gap / 12.0, 0.0],
            jerk * gap * gap / 20.0,
        ),
    ];
    tests.iter().all(|(at_start, at_end, allowed)| {
        let (a, a_share) = early.edge.sum(from, *at_start);
        let (b, b_share) = late.edge.sum(to, *at_end);
        let sigma = (noise * (a_share + b_share)).sqrt();
        (a + b).length() <= allowed + DOUBT * sigma
    })
}

/// The simplest curve the points allow, and one with two more powers of time. The
/// spare ones let the uncertainty cover a bend too slight for the points to show.
fn simplest(points: &[Seen], noise: f64) -> Option<(Curve, Curve)> {
    const SPARE: usize = 2;
    let found = (2..=MAX_DEGREE - SPARE).find_map(|degree| {
        let plain = Curve::through(points, degree)?;
        let spare = Curve::through(points, degree + SPARE)?;
        let chance = if degree + SPARE == MAX_DEGREE {
            Chance::OneIn1000
        } else {
            Chance::OneIn10
        };
        (!plain.needs(&spare, noise, chance)).then_some((plain, spare))
    })?;
    (!found.1.is_too_rough(noise)).then_some(found)
}
