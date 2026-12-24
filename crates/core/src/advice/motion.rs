//! The points as a path, and the stretches of it that a simple curve follows.

use crate::analysis::{Analysis, Row};
use crate::geom::{Point, small_sample_widening};
use crate::project::{Project, TrackedObject};
use nalgebra::{Matrix3, Matrix3x2, RowVector2, Vector3};
use std::collections::BTreeMap;
use std::ops::Range;

/// Error in pixels that tracking can have without its points scattering.
pub const UNSEEN: f64 = 0.3;

/// A point this many times the usual scatter from a curve is not on it.
const OUTLIER: f64 = 4.5;

/// Trying curves takes the square of the number of points, so a longer track is
/// thinned to about this many. A minute at 240 frames a second took ten seconds.
const MOST: usize = 1000;

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub time: f64,
    pub place: Point,
}

/// An object's longest run of points, in real units.
pub struct Motion {
    pub spots: Vec<Spot>,
    /// Speed at each spot, or 0 where it is not known.
    pub speeds: Vec<f64>,
    /// How far a point can be from a curve that describes it.
    pub reach: f64,
    /// Width of the object.
    pub width: f64,
    /// Metres in the project's unit of length, if it has a scale in a known unit.
    pub metres: Option<f64>,
}

impl Motion {
    pub fn of(project: &Project, object: &TrackedObject, analysis: &Analysis) -> Option<Self> {
        let rows = longest_run(&wanted(object, analysis));
        let middle = rows.get(rows.len() / 2)?;
        let pixel = pixel_size(project, object, middle)?;
        let rows = thinned(rows);
        let spots: Vec<Spot> = rows.iter().map(|row| spot(row)).collect();
        let speed = |row: &&Row| row.state.velocity.map_or(0.0, |v| v.magnitude().value);
        let mut radii: Vec<f64> = object.marks.values().map(|m| m.radius).collect();
        Some(Self {
            speeds: rows.iter().map(speed).collect(),
            reach: reach(&spots, pixel),
            spots,
            width: 2.0 * median(&mut radii) * pixel,
            metres: metres(&analysis.unit),
        })
    }
}

/// The points to look at: those between the times of the user's fit, if it has any.
fn wanted<'a>(object: &TrackedObject, analysis: &'a Analysis) -> Vec<&'a Row> {
    let between = object.fit.and_then(|fit| fit.between);
    let (from, to) = between.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
    let rows = analysis.rows.iter();
    rows.filter(|row| (from..=to).contains(&row.video_time))
        .collect()
}

pub fn thinned(rows: Vec<&Row>) -> Vec<&Row> {
    let step = rows.len().div_ceil(MOST).max(1);
    rows.into_iter().step_by(step).collect()
}

/// Runs can lie a pixel apart, so they are not looked at together.
fn longest_run<'a>(rows: &[&'a Row]) -> Vec<&'a Row> {
    let mut runs: BTreeMap<Option<u32>, Vec<&Row>> = BTreeMap::new();
    for row in rows {
        runs.entry(row.run).or_default().push(row);
    }
    runs.into_values().max_by_key(Vec::len).unwrap_or_default()
}

fn spot(row: &Row) -> Spot {
    let place = row.state.position;
    Spot {
        time: row.state.time,
        place: Point::new(place.x.value, place.y.value),
    }
}

/// Real size of a pixel where a point is.
pub fn pixel_size(project: &Project, object: &TrackedObject, row: &Row) -> Option<f64> {
    let mapping = project.mapping().ok()?;
    let at = object.marks.get(&row.frame)?.pixel;
    let across = mapping.to_world(at + Point::new(0.5, 0.0));
    let size = across.distance(mapping.to_world(at + Point::new(-0.5, 0.0)));
    (size.is_finite() && size > 0.0).then_some(size)
}

fn metres(unit: &str) -> Option<f64> {
    match unit.trim() {
        "m" => Some(1.0),
        "cm" => Some(0.01),
        "mm" => Some(0.001),
        "km" => Some(1000.0),
        _ => None,
    }
}

pub fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

pub fn reach(spots: &[Spot], pixel: f64) -> f64 {
    (OUTLIER * scatter(spots)).max(UNSEEN * pixel)
}

/// Usual error of a point along one axis. Each is compared with a parabola through
/// it and its four neighbours. The median leaves out the few points beside a bounce.
pub fn scatter(spots: &[Spot]) -> f64 {
    // The middle of five points pulls the parabola towards itself.
    const LEFT: f64 = 18.0 / 35.0;
    let mut off: Vec<f64> = spots
        .windows(5)
        .filter_map(|five| Some(five[2].place - Curve::through(five, true)?.at(five[2].time)))
        .flat_map(|miss| [miss.x.abs(), miss.y.abs()])
        .filter(|miss| *miss > 0.0)
        .collect();
    let count = (spots.len().saturating_sub(4)).max(1);
    // Half of the errors in a normal spread are less than 0.6745 of its deviation.
    median(&mut off) / 0.6745 / LEFT.sqrt() * small_sample_widening(count)
}

/// `start + speed t + bend t^2 / 2`, with `t` from the middle of its points.
pub struct Curve {
    middle: f64,
    start: Point,
    pub speed: Point,
    pub bend: Point,
    /// Error of `bend` for each unit of scatter.
    pub loose: f64,
}

impl Curve {
    /// Least squares. A straight line if it may not bend.
    pub fn through(spots: &[Spot], may_bend: bool) -> Option<Self> {
        let (first, last) = (spots.first()?.time, spots.last()?.time);
        let (middle, half) = ((first + last) / 2.0, (last - first) / 2.0);
        if half <= 0.0 {
            return None;
        }
        let base = spots[0].place;
        let mut normal = Matrix3::zeros();
        let mut right = Matrix3x2::zeros();
        for spot in spots {
            let u = (spot.time - middle) / half;
            let row = Vector3::new(1.0, u, if may_bend { u * u / 2.0 } else { 0.0 });
            let place = spot.place - base;
            normal += row * row.transpose();
            right += row * RowVector2::new(place.x, place.y);
        }
        if !may_bend {
            normal[(2, 2)] = 1.0;
        }
        let spread = normal.try_inverse()?;
        let found = spread * right;
        let part = |k: usize, power: i32| {
            Point::new(found[(k, 0)], found[(k, 1)]) * half.powi(power).recip()
        };
        Some(Self {
            middle,
            start: part(0, 0) + base,
            speed: part(1, 1),
            bend: part(2, 2),
            loose: spread[(2, 2)].max(0.0).sqrt() / (half * half),
        })
    }

    pub fn at(&self, time: f64) -> Point {
        let t = time - self.middle;
        self.start + self.speed * t + self.bend * (t * t / 2.0)
    }

    fn follows(&self, spots: &[Spot], reach: f64) -> bool {
        let near = |s: &Spot| {
            let miss = s.place - self.at(s.time);
            miss.x.abs().max(miss.y.abs()) <= reach
        };
        spots.iter().all(near)
    }
}

/// Every stretch of at least `least` points that one curve follows and that cannot
/// be made longer.
pub fn stretches(spots: &[Spot], may_bend: bool, reach: f64, least: usize) -> Vec<Range<usize>> {
    let follows = |range: Range<usize>| {
        let part = &spots[range];
        Curve::through(part, may_bend).is_none_or(|curve| curve.follows(part, reach))
    };
    let mut found = Vec::new();
    let mut from = 0;
    for to in 1..=spots.len() {
        if follows(from..to) {
            continue;
        }
        found.push(from..to - 1);
        from += 1;
        while !follows(from..to) {
            from += 1;
        }
    }
    found.push(from..spots.len());
    found.retain(|range| range.len() >= least);
    found
}
