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
use crate::geom::{self, Cov2, Measured};
use crate::kinematics::{
    Errors, Sample, State, Track, Vector, differentiate_values, place_widening,
};
use crate::measure::{Ruler, is_in_view};
use crate::project::{Project, TrackedObject, is_inside, part_of};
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
    /// How many places have the sizes of their errors taken on trust, as there are too few of
    /// their kind to judge them from their scatter.
    pub assumed: usize,
    /// The most frames from one place to the next that a speed was worked out across.
    pub longest_step: usize,
    /// The same in seconds.
    pub longest_time: f64,
}

/// A frame with both, before anything is worked out from its neighbours.
#[derive(Clone, Copy)]
struct Pair {
    frame: usize,
    /// Where the two are in the picture.
    pixels: [geom::Point; 2],
    sample: Sample,
    /// The part of its error that is of followed places.
    followed: Cov2,
    /// The part of that which tracking may still have understated.
    understated: Cov2,
    /// What it shares with others from the same clicks.
    clicks: [Vector; 2],
    /// Which clicks both were followed from.
    runs: [Option<u32>; 2],
    /// Which sides of their marked bounces both are on; see [`Row::part`](super::Row::part).
    parts: [usize; 2],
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
        let scale = self.calibration.scale_uncertainty();
        let ruler = match scale {
            Some(_) => None,
            None => Some(Ruler::new(self)?),
        };
        let (nudged, share) = ruler.as_ref().map_or((&[][..], 0.0), Ruler::doubts);
        // A place that is lost when the marks move could be anywhere.
        let is_sure = |pair: &Pair| {
            let mut mappings = nudged.iter().flatten();
            mappings.all(|mapping| {
                let is_seen = |at| is_in_view(mapping, at) && mapping.to_world(at).is_finite();
                pair.pixels.into_iter().all(is_seen)
            })
        };
        let mut all = pairs(self, object, other, &self.mapping()?);
        all.retain(is_sure);
        let parts = stretches(all);
        let mut rows = motion(&parts, self.window);
        if let Some(part) = scale {
            for state in rows.values_mut() {
                *state = wider(*state, |quantity| Some(part * quantity.of(state)?.value));
            }
        }
        for marks in nudged {
            for (frame, change) in changes(&parts, self.window, marks) {
                if let Some(state) = rows.get_mut(&frame) {
                    *state = wider(*state, |q| Some(q.of(&change)?.value * share));
                }
            }
        }
        let to_check = |frame| object.is_to_check(frame) || other.is_to_check(frame);
        let all = || parts.iter().flatten();
        let steps = || {
            let parts = parts.iter().filter(|part| part.len() > 2);
            parts.flat_map(|part| part.windows(2).map(|two| [two[0], two[1]]))
        };
        let assumed = [false, true].map(|linked| {
            let sizes = parts.iter().filter(|part| is_linked(part) == linked);
            let sizes = sizes.map(Vec::len);
            let is_judged = sizes.clone().any(|size| size >= ENOUGH);
            if is_judged { 0 } else { sizes.sum() }
        });
        Ok(Relative {
            is_followed: all().any(Pair::is_followed),
            assumed: assumed[0] + assumed[1],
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
/// a new click on either, where the places can jump, across a marked bounce of either, or
/// across a hole. A frame inside such a mark is alone, as it belongs to neither side.
fn stretches(all: Vec<Pair>) -> Vec<Vec<Pair>> {
    // Of all places. The few that somebody put right by hand can lie far apart, and would
    // make a hole look like their usual step.
    let usual = usual_step(&all);
    type Place = ([Option<u32>; 2], [usize; 2], Option<usize>);
    let mut groups: BTreeMap<Place, Vec<Pair>> = BTreeMap::new();
    for pair in all {
        let alone = pair.parts.into_iter().any(is_inside).then_some(pair.frame);
        let place = (pair.runs, pair.parts, alone);
        groups.entry(place).or_default().push(pair);
    }
    let parts = groups.into_values();
    let mut parts: Vec<Vec<Pair>> = parts.flat_map(|part| without_holes(&part, usual)).collect();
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
    let part = |which: &TrackedObject, frame| part_of(&which.bounces, frame);
    let parts = |frame| [part(object, frame), part(other, frame)];
    let [object, other] = [object, other].map(|which| used(project, which, mapping).points);
    // If all pieces of an object are short, `used` has made its errors larger already.
    let judged = [(&object, 0), (&other, 1)]
        .map(|(points, which)| has_long_piece(points, |frame| parts(frame)[which]));
    let [object_judged, other_judged] = judged;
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
            pixels: [a, b].map(|point| point.mark.pixel),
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
            parts: parts(a.frame),
        })
    };
    object.iter().filter_map(pair).collect()
}

/// Counted as [`used`] does, by the run and the side of a marked bounce.
fn has_long_piece(points: &[Point], part: impl Fn(usize) -> usize) -> bool {
    let mut sizes: BTreeMap<(u32, usize), usize> = BTreeMap::new();
    for point in points {
        let part = part(point.frame);
        if let Some(run) = point.run.filter(|_| !is_inside(part)) {
            *sizes.entry((run, part)).or_default() += 1;
        }
    }
    sizes.values().any(|size| *size >= ENOUGH)
}

/// In seconds.
fn step(from: &Pair, to: &Pair) -> f64 {
    to.sample.time - from.sample.time
}

fn usual_step(pairs: &[Pair]) -> Option<f64> {
    let mut steps: Vec<f64> = pairs.windows(2).map(|p| step(&p[0], &p[1])).collect();
    steps.sort_by(f64::total_cmp);
    // The shorter of the middle two, so that of two steps the long one is the hole.
    steps.get(steps.len().saturating_sub(1) / 2).copied()
}

/// Cut where a step is far longer than most.
fn without_holes(pairs: &[Pair], usual: Option<f64>) -> Vec<Vec<Pair>> {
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
        // Each side of a bounce is judged by its own scatter.
        let is_other_side = |k: &usize| alike[*k][0].parts != alike[*k - 1][0].parts;
        let changed: Vec<usize> = (1..alike.len()).filter(is_other_side).collect();
        let errors = if linked {
            Errors::Followed
        } else {
            Errors::All
        };
        let states = Track::new(&samples, &changed, window, errors).states();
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

/// By frame, how much further everything is by the first of these mappings than by the second.
/// Only the values count. Speeds and accelerations are sums of places, so those of the
/// differences are the differences of theirs.
fn changes(
    parts: &[Vec<Pair>],
    window: usize,
    [up, down]: &[Mapping; 2],
) -> impl Iterator<Item = (usize, State)> {
    let sample = |pair: &Pair| {
        let [object, other] = pair.pixels.map(|at| up.to_world(at) - down.to_world(at));
        Sample {
            position: object - other,
            ..pair.sample
        }
    };
    let samples = parts.iter().map(|part| part.iter().map(sample).collect());
    let samples: Vec<Vec<Sample>> = samples.collect();
    let states = differentiate_values(&samples, window).concat();
    parts.iter().flatten().map(|pair| pair.frame).zip(states)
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
