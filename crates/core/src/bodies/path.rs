//! How far an object has travelled along its path.
//!
//! Adding up the distances between noisy points gives too much, because noise
//! sideways lengthens every step, and a still object seems to wander for ever.
//! Here each step counts only along the direction of motion, which is known far
//! better than any one point. What noise in that direction still adds is worked
//! out and taken away.

mod wander;

use super::steady::check_all;
use super::{Body, BodyError};
use crate::geom::{Measured, Point};
use crate::kinematics::{
    MAX_WINDOW, MIN_WINDOW, Sample, State, Vector, differentiate_with_scatter, place_widening,
};
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use wander::Wander;

/// Slower than this many standard deviations, a direction means nothing.
const CLEAR: f64 = 3.0;

/// Noise makes a still object pass that about once in ninety steps. A movement
/// has to pass this somewhere, which noise does once in some hundred thousand.
const SURE: f64 = 5.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathLength {
    /// Time, and the distance travelled up to then.
    pub points: Vec<(f64, Measured)>,
    /// What to know before trusting the numbers.
    pub notes: Vec<String>,
}

/// Distance travelled since the first point. `window` is as for
/// [`crate::kinematics::differentiate`], and `scale_uncertainty` as for [`super::steady`].
///
/// Where the object rests, only its overall change of place counts. Where it seems
/// to rest but strays further than noise would take it, more smoothing than
/// `window` is used to see it move, and a note says so. Where it was missing, its
/// path is taken to be a smooth arc.
///
/// A camera held by hand sways slowly, and that looks like real movement. A long
/// rest in such a clip can add a few centimetres to the path, without a note.
pub fn path_length(
    body: &Body,
    window: usize,
    scale_uncertainty: f64,
) -> Result<PathLength, BodyError> {
    path_with(body, window, scale_uncertainty, 1.0)
}

/// As [`path_length`], for an object that was followed from picture to picture. Neighbouring
/// places are then off together, which their scatter does not show. That looks like slow
/// movement, so a movement has to be clearer to count, and every uncertainty is wider.
pub fn path_length_followed(
    body: &Body,
    window: usize,
    scale_uncertainty: f64,
) -> Result<PathLength, BodyError> {
    path_with(body, window, scale_uncertainty, place_widening())
}

/// `more` is how much further off places and speeds may be than the scatter shows.
fn path_with(
    body: &Body,
    window: usize,
    scale_uncertainty: f64,
    more: f64,
) -> Result<PathLength, BodyError> {
    check_all(std::slice::from_ref(body), scale_uncertainty)?;
    let walk = Walk::new(&body.track, window, more);
    let states = walk.states(0);
    if states.len() < 3 {
        return Err(BodyError::TooFewPoints(body.name.clone()));
    }
    let size = 1.0 - body.nearer.value;
    // Everything that stretches the whole path alike.
    let stretch = scale_uncertainty.hypot(body.nearer.sigma / size);
    let mut found = Found::default();
    walk.follow(0, 0, states.len() - 1, &mut found);
    let points = add_up(&found.legs, states)
        .into_iter()
        .zip(states)
        .map(|(length, state)| {
            let value = length.value * size;
            let sigma = (length.sigma * size).hypot(value * stretch);
            (state.time, Measured::new(value, sigma))
        })
        .collect();
    Ok(PathLength {
        points,
        notes: gap_note(states).into_iter().chain(found.notes()).collect(),
    })
}

/// Part of the path between two points, with none counted in between.
#[derive(Clone, Copy)]
struct Leg {
    from: usize,
    to: usize,
    length: f64,
    /// Direction in which errors of the end points change the length. Zero if
    /// they do not.
    along: Point,
    /// Variance from anything but the two end points.
    variance: f64,
}

#[derive(Default)]
struct Found {
    legs: Vec<Leg>,
    /// The most smoothing that a slow stretch was given, if any was.
    smoothed: Option<usize>,
    /// Straying that no smoothing turned into movement.
    unexplained: Wander,
}

impl Found {
    fn notes(&self) -> impl Iterator<Item = String> {
        let slow = self.smoothed.map(|points| {
            format!(
                "The object moves so slowly in places that {points} points of smoothing were used there. If it was really at rest, its marks wandered and its path is given too long."
            )
        });
        let unseen = self.unexplained.is_clear().then(|| {
            "Where the object seems to rest, its marks stray by more than their uncertainty. If it was moving slowly there, its path is given too short. Tracking fewer frames a second shows slow movement better.".to_owned()
        });
        slow.into_iter().chain(unseen)
    }
}

/// One track with several amounts of smoothing, each worked out when needed.
struct Walk<'a> {
    track: &'a [Sample],
    /// How much further off everything may be than the scatter shows.
    more: f64,
    levels: Vec<(usize, OnceCell<Vec<State>>)>,
}

impl<'a> Walk<'a> {
    fn new(track: &'a [Sample], window: usize, more: f64) -> Self {
        let wider = |w: &usize| (*w < MAX_WINDOW).then(|| (w * 3).div_ceil(2).min(MAX_WINDOW));
        let windows = std::iter::successors(Some(window.clamp(MIN_WINDOW, MAX_WINDOW)), wider);
        Self {
            track,
            more,
            levels: windows.map(|w| (w, OnceCell::new())).collect(),
        }
    }

    fn states(&self, level: usize) -> &[State] {
        let (window, states) = &self.levels[level];
        states.get_or_init(|| {
            let states = differentiate_with_scatter(self.track, *window);
            states.into_iter().map(|s| widened(s, self.more)).collect()
        })
    }

    /// Add the legs between two points.
    fn follow(&self, level: usize, from: usize, to: usize, found: &mut Found) {
        let states = self.states(level);
        let steps: Vec<Option<(Leg, f64)>> =
            (from..to).map(|k| step(states, k, self.more)).collect();
        let mut slow_since = None;
        let mut at = from;
        for run in steps.chunk_by(|a, b| a.is_some() == b.is_some()) {
            if run.iter().flatten().any(|(_, clarity)| *clarity > SURE) {
                if let Some(start) = slow_since.take() {
                    self.slow(level, start, at, found);
                }
                found.legs.extend(run.iter().flatten().map(|(leg, _)| *leg));
            } else {
                slow_since.get_or_insert(at);
            }
            at += run.len();
        }
        if let Some(start) = slow_since {
            self.slow(level, start, at, found);
        }
    }

    /// A stretch with no clear direction. A short one beside a movement is an
    /// object turning back, starting or stopping. Any other is an object at rest,
    /// unless it strays.
    fn slow(&self, level: usize, from: usize, to: usize, found: &mut Found) {
        let states = self.states(level);
        let beside = from > 0 || to + 1 < states.len();
        let short = beside && to - from < self.levels[level].0;
        if let (true, Some(leg)) = (short, turn_back(states, from, to)) {
            found.legs.push(leg);
            return;
        }
        let wander = Wander::of(&states[from..=to]);
        if let (true, Some((window, _))) = (wander.is_clear(), self.levels.get(level + 1)) {
            found.smoothed = found.smoothed.max(Some(*window));
            self.follow(level + 1, from, to, found);
            return;
        }
        found.unexplained.add(wander);
        let mut leg = change_of_place(states, from, to);
        if beside && !wander.is_known() {
            // Too few points to tell rest from movement slower than its noise.
            let time = states[to].time - states[from].time;
            let hidden = states[from].velocity.map_or(0.0, largest) * time;
            leg.variance += hidden * hidden / 3.0;
        }
        found.legs.push(leg);
    }
}

fn widened(state: State, more: f64) -> State {
    let wider = |m: Measured| Measured::new(m.value, m.sigma * more);
    let both = |v: Vector| Vector {
        x: wider(v.x),
        y: wider(v.y),
    };
    State {
        time: state.time,
        position: both(state.position),
        velocity: state.velocity.map(both),
        acceleration: state.acceleration.map(both),
    }
}

fn dot(a: Point, b: Point) -> f64 {
    a.x * b.x + a.y * b.y
}

fn values(v: Vector) -> Point {
    Point::new(v.x.value, v.y.value)
}

fn largest(v: Vector) -> f64 {
    v.x.sigma.max(v.y.sigma)
}

/// Variance of a vector along a direction.
fn variance_along(v: Vector, direction: Point) -> f64 {
    (v.x.sigma * direction.x).powi(2) + (v.y.sigma * direction.y).powi(2)
}

fn across(direction: Point) -> Point {
    Point::new(-direction.y, direction.x)
}

/// The step after point `k`, and its speed in standard deviations. `None` if its
/// direction is not clear. `more` is how much wider the uncertainties are than the scatter.
fn step(states: &[State], k: usize, more: f64) -> Option<(Leg, f64)> {
    let (a, b) = (states[k], states[k + 1]);
    let (va, vb) = (a.velocity?, b.velocity?);
    let (u, v) = (values(va), values(vb));
    let time = b.time - a.time;
    let mean = (u + v) * 0.5;
    let speed = mean.length();
    let clarity = speed / largest(va).max(largest(vb));
    if dot(u, v) < 0.0 || clarity.is_nan() || clarity <= CLEAR {
        return None;
    }
    let (from, to) = (k, k + 1);
    let along = mean * (1.0 / speed);
    let straight = dot(values(b.position) - values(a.position), along);
    // From the chord to the arc between the two directions.
    let half = (u.x * v.y - u.y * v.x).atan2(dot(u, v)) / 2.0;
    let bulge = if half.abs() > 1e-6 {
        half / half.sin()
    } else {
        1.0
    };
    // The direction leans towards the noise in this very step, and that adds. What
    // neighbours share moves both ends alike, so only the scatter counts for this.
    let sideways = across(along);
    let turn = variance_along(va, sideways).max(variance_along(vb, sideways));
    let added = turn / (more * more) * time / (2.0 * speed);
    let noise = variance_along(a.position, sideways) + variance_along(b.position, sideways);
    let leg = Leg {
        from,
        to,
        length: straight * bulge - added,
        along,
        variance: noise * turn / (speed * speed),
    };
    Some((leg, clarity))
}

/// The path while the velocity goes steadily from that at one point to that at
/// another. `None` if either is not known.
fn turn_back(states: &[State], from: usize, to: usize) -> Option<Leg> {
    let (a, b) = (states[from], states[to]);
    let (u, v) = (a.velocity?, b.velocity?);
    let time = b.time - a.time;
    Some(Leg {
        from,
        to,
        length: time * mean_speed(values(u), values(v)),
        along: Point::default(),
        variance: time * time * (largest(u).powi(2) + largest(v).powi(2)) / 4.0,
    })
}

/// All that is certain of the movement of an object at rest.
fn change_of_place(states: &[State], from: usize, to: usize) -> Leg {
    let (a, b) = (states[from], states[to]);
    let change = values(b.position) - values(a.position);
    let length = change.length();
    let along = change * (1.0 / length.max(f64::MIN_POSITIVE));
    let variance = |d: Point| variance_along(a.position, d) + variance_along(b.position, d);
    let moved = length > CLEAR * variance(along).sqrt();
    let leg = Leg {
        from,
        to,
        length: 0.0,
        along: Point::default(),
        // Not having seen a move is not proof that there was none.
        variance: variance(Point::new(0.5, 0.5)),
    };
    if moved {
        Leg {
            length: length - variance(across(along)) / (2.0 * length),
            along,
            variance: 0.0,
            ..leg
        }
    } else {
        leg
    }
}

/// Mean speed while the velocity changes steadily from one to another, as it
/// does within the curve that each velocity comes from.
fn mean_speed(from: Point, to: Point) -> f64 {
    const PARTS: u32 = 32;
    let part = |i| (f64::from(i) + 0.5) / f64::from(PARTS);
    let speeds = (0..PARTS).map(|i| (from + (to - from) * part(i)).length());
    speeds.sum::<f64>() / f64::from(PARTS)
}

/// Distance at each point. A point shared by two legs in the same direction adds
/// to one what it takes from the other, so errors do not pile up along a line.
fn add_up(legs: &[Leg], states: &[State]) -> Vec<Measured> {
    let mut lengths = vec![Measured::default(); states.len()];
    let (mut total, mut settled) = (0.0, 0.0);
    let mut last = Point::default();
    for leg in legs {
        for inside in &mut lengths[leg.from + 1..leg.to] {
            *inside = lengths_so_far(total, settled, states[leg.from], last);
        }
        settled += variance_along(states[leg.from].position, last - leg.along) + leg.variance;
        total += leg.length;
        last = leg.along;
        lengths[leg.to] = lengths_so_far(total, settled, states[leg.to], last);
    }
    lengths
}

fn lengths_so_far(total: f64, settled: f64, end: State, along: Point) -> Measured {
    let variance = settled + variance_along(end.position, along);
    Measured::new(total, variance.sqrt())
}

fn gap_note(states: &[State]) -> Option<String> {
    let steps: Vec<f64> = states.windows(2).map(|w| w[1].time - w[0].time).collect();
    let mut sorted = steps.clone();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted[sorted.len() / 2];
    let gaps = steps.iter().filter(|s| **s > 1.5 * usual).count();
    let s = if gaps == 1 { "" } else { "s" };
    (gaps > 0).then(|| {
        format!(
            "The object was missing {gaps} time{s}. Its path there is taken as a smooth arc, so any extra distance it covered is not counted."
        )
    })
}
