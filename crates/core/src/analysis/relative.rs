//! The motion of one object as seen from another.
//!
//! Where the axes start does nothing to the way from one object to the other, so its error
//! is in none of these numbers. The scale stretches that way like any other length, so its
//! error stays. Each object has an error of its own in each frame, and both count. Of a
//! followed object, those of neighbouring frames go together, and so does the click that all
//! of its places were followed from.

use super::runs::{ENOUGH, Point, UNDERSTATED, used};
use super::{Quantity, click_error};
use crate::calibration::{CalibrationError, Mapping};
use crate::geom::{Cov2, Measured};
use crate::kinematics::{
    Sample, State, Vector, differentiate_followed, differentiate_runs, place_widening,
};
use crate::measure::Ruler;
use crate::project::{Project, TrackedObject};
use std::collections::BTreeMap;

/// Times from one frame can differ by this much, in seconds, if a file rounds them.
const AT_ONCE: f64 = 2e-6;

/// A step this many times the usual one is a hole, and no speed is worked out across it.
const HOLE: f64 = 3.0;

/// Both objects in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    pub frame: usize,
    /// From the other object, along the axes of the project. With all of its uncertainty,
    /// unlike that of a [`Row`](super::Row).
    pub state: State,
    /// Following may have got one of the two wrong, and nobody has looked.
    pub to_check: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relative {
    /// The frames that have both, in order of time.
    pub rows: Vec<Apart>,
    /// Whether any place was followed, and not only clicked frame by frame.
    pub is_followed: bool,
    /// Whether the sizes of the errors are taken on trust, as there are too few places to
    /// judge them from their scatter.
    pub is_assumed: bool,
    /// The most frames from one place to the next that a speed was worked out across.
    pub longest_step: usize,
    /// The same in seconds.
    pub longest_time: f64,
}

/// A frame with both, before anything is worked out from its neighbours.
#[derive(Clone, Copy)]
struct Pair {
    frame: usize,
    sample: Sample,
    /// The part of its error that is of followed places.
    followed: Cov2,
    /// The part of that which tracking may still have understated.
    understated: Cov2,
    /// What it shares with others from the same clicks.
    clicks: [Vector; 2],
    /// Which clicks both were followed from.
    runs: [Option<u32>; 2],
}

impl Pair {
    fn is_followed(&self) -> bool {
        self.runs.iter().any(Option::is_some)
    }

    /// Whether its error is off together with those of its neighbours. It hardly is if one
    /// of the two was clicked frame by frame, as those errors are so much larger.
    fn is_linked(&self) -> bool {
        const HARDLY: f64 = 0.1;
        self.followed.sigma_max() > HARDLY * self.sample.cov.sigma_max()
    }
}

fn is_linked(part: &[Pair]) -> bool {
    part.iter().any(Pair::is_linked)
}

impl Project {
    /// The motion of `object` as seen from `other`, in the frames that have both. Nothing is
    /// worked out for the rest.
    pub fn relative(
        &self,
        object: &TrackedObject,
        other: &TrackedObject,
    ) -> Result<Relative, CalibrationError> {
        let parts = stretches(self, object, other, &self.mapping()?);
        let mut rows = motion(&parts, self.window);
        if let Some(part) = self.calibration.scale_uncertainty() {
            for state in rows.values_mut() {
                *state = wider(*state, |quantity| Some(part * quantity.of(state)?.value));
            }
        } else {
            let ruler = Ruler::new(self)?;
            let (pairs, share) = ruler.doubts();
            for pair in pairs {
                let moved = pair.map(|m| motion(&stretches(self, object, other, &m), self.window));
                rows = rows
                    .into_iter()
                    // A place that is lost when the marks move could be anywhere.
                    .filter_map(|(frame, state)| {
                        let [a, b] = [moved[0].get(&frame)?, moved[1].get(&frame)?];
                        let by = |q: Quantity| Some((q.of(a)?.value - q.of(b)?.value) * share);
                        Some((frame, wider(state, by)))
                    })
                    .collect();
            }
        }
        let to_check = |frame| object.is_to_check(frame) || other.is_to_check(frame);
        let all = || parts.iter().flatten();
        let steps = || {
            let parts = parts.iter().filter(|part| part.len() > 2);
            parts.flat_map(|part| part.windows(2).map(|two| [two[0], two[1]]))
        };
        let judged = |linked: bool| {
            let mut alike = parts.iter().filter(|part| is_linked(part) == linked);
            alike.clone().next().is_none() || alike.any(|part| part.len() >= ENOUGH)
        };
        Ok(Relative {
            is_followed: all().any(Pair::is_followed),
            is_assumed: !(judged(true) && judged(false)),
            longest_step: steps().map(|[a, b]| b.frame - a.frame).max().unwrap_or(0),
            longest_time: steps()
                .map(|[a, b]| b.sample.time - a.sample.time)
                .fold(0.0, f64::max),
            rows: rows
                .into_iter()
                .map(|(frame, state)| Apart {
                    frame,
                    state,
                    to_check: to_check(frame),
                })
                .collect(),
        })
    }
}

/// Add an error to each value.
fn wider(state: State, by: impl Fn(Quantity) -> Option<f64>) -> State {
    let add = |[x, y]: [Quantity; 2], to: Vector| Vector {
        x: Measured::new(to.x.value, to.x.sigma.hypot(by(x).unwrap_or(0.0))),
        y: Measured::new(to.y.value, to.y.sigma.hypot(by(y).unwrap_or(0.0))),
    };
    use Quantity::{Ax, Ay, Vx, Vy, X, Y};
    State {
        time: state.time,
        position: add([X, Y], state.position),
        velocity: state.velocity.map(|v| add([Vx, Vy], v)),
        acceleration: state.acceleration.map(|a| add([Ax, Ay], a)),
    }
}

/// The frames with both, in stretches that a speed can be worked out in. None reaches across
/// a new click on either, where the places can jump, or across a hole.
fn stretches(
    project: &Project,
    object: &TrackedObject,
    other: &TrackedObject,
    mapping: &Mapping,
) -> Vec<Vec<Pair>> {
    let mut groups: BTreeMap<[Option<u32>; 2], Vec<Pair>> = BTreeMap::new();
    for pair in pairs(project, object, other, mapping) {
        groups.entry(pair.runs).or_default().push(pair);
    }
    let mut parts: Vec<Vec<Pair>> = groups.into_values().flat_map(without_holes).collect();
    parts.sort_by_key(|part| part[0].frame);
    parts
}

/// The frames in which both are known, in order of time.
fn pairs(
    project: &Project,
    object: &TrackedObject,
    other: &TrackedObject,
    mapping: &Mapping,
) -> Vec<Pair> {
    let [object, other] = [object, other].map(|which| used(project, which, mapping).points);
    // If all runs of an object are short, `used` has made its errors larger already.
    let [object_judged, other_judged] = [&object, &other].map(|points| has_long_run(points));
    let pair = |a: &Point| {
        let at = other.binary_search_by_key(&a.frame, |b| b.frame).ok()?;
        let b = &other[at];
        // Marks from a file can disagree about when a frame was.
        if (a.sample.time - b.sample.time).abs() > AT_ONCE {
            return None;
        }
        let of = |point: &Point, is_in: bool| match point.run {
            Some(_) if is_in => point.sample.cov,
            _ => Cov2::default(),
        };
        Some(Pair {
            frame: a.frame,
            sample: Sample {
                time: a.sample.time,
                position: a.sample.position - b.sample.position,
                cov: a.sample.cov + b.sample.cov,
            },
            followed: of(a, true) + of(b, true),
            understated: of(a, object_judged) + of(b, other_judged),
            clicks: [a, b].map(|point| match point.run {
                Some(_) => click_error(mapping, &point.mark),
                None => Vector::default(),
            }),
            runs: [a.run, b.run],
        })
    };
    object.iter().filter_map(pair).collect()
}

fn has_long_run(points: &[Point]) -> bool {
    let mut sizes: BTreeMap<u32, usize> = BTreeMap::new();
    for run in points.iter().filter_map(|point| point.run) {
        *sizes.entry(run).or_default() += 1;
    }
    sizes.values().any(|size| *size >= ENOUGH)
}

/// Cut where a step is far longer than most.
fn without_holes(pairs: Vec<Pair>) -> Vec<Vec<Pair>> {
    let step = |a: &Pair, b: &Pair| b.sample.time - a.sample.time;
    let mut steps: Vec<f64> = pairs.windows(2).map(|p| step(&p[0], &p[1])).collect();
    steps.sort_by(f64::total_cmp);
    // The shorter of the middle two, so that of two steps the long one is the hole.
    let usual = steps.get(steps.len().saturating_sub(1) / 2).copied();
    let is_near = |a: &Pair, b: &Pair| usual.is_none_or(|usual| step(a, b) <= HOLE * usual);
    pairs.chunk_by(is_near).map(<[Pair]>::to_vec).collect()
}

/// By frame, with all errors but that of the scale.
fn motion(parts: &[Vec<Pair>], window: usize) -> BTreeMap<usize, State> {
    let mut found = BTreeMap::new();
    // Places put by hand are much rougher, so each kind is judged by itself.
    for linked in [false, true] {
        let alike = parts.iter().filter(|part| is_linked(part) == linked);
        let alike: Vec<&Vec<Pair>> = alike.collect();
        let is_judged = alike.iter().any(|part| part.len() >= ENOUGH);
        let sample = |pair: &Pair| {
            let mut sample = pair.sample;
            if !is_judged {
                let more = pair.understated;
                let by = UNDERSTATED * UNDERSTATED - 1.0;
                let grown = [more.xx, more.xy, more.yy].map(|part| part * by);
                let [xx, xy, yy] = grown;
                sample.cov = sample.cov + Cov2 { xx, xy, yy };
            }
            sample
        };
        let samples = alike.iter().map(|part| part.iter().map(sample).collect());
        let samples: Vec<Vec<Sample>> = samples.collect();
        let states = if linked {
            differentiate_followed(&samples, window)
        } else {
            differentiate_runs(&samples, window)
        };
        for (pair, mut state) in alike.into_iter().flatten().zip(states.concat()) {
            state.position = Vector {
                x: whole(state.position.x, pair, |cov| cov.xx, |click| click.x),
                y: whole(state.position.y, pair, |cov| cov.yy, |click| click.y),
            };
            found.insert(pair.frame, state);
        }
    }
    found
}

/// A place with what its scatter does not show: how neighbours are off together, and the
/// clicks that all of them were followed from.
fn whole(
    own: Measured,
    pair: &Pair,
    along: fn(Cov2) -> f64,
    click: fn(Vector) -> Measured,
) -> Measured {
    // Only the followed one of the two is off together with its neighbours.
    let (followed, all) = (along(pair.followed), along(pair.sample.cov));
    let part = if all > 0.0 { followed / all } else { 1.0 };
    let more = 1.0 + part * (place_widening().powi(2) - 1.0);
    let clicks = pair.clicks.map(|error| click(error).sigma);
    let sigma = own.sigma * more.sqrt();
    Measured::new(own.value, sigma.hypot(clicks[0]).hypot(clicks[1]))
}
