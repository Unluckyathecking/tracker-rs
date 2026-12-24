//! Which marks are used, and how certain each one is.

use super::{LeftOut, Row, click_error, split};
use crate::calibration::{CLICK_SIGMA, Mapping};
use crate::geom::Cov2;
use crate::kinematics::{
    NOISE_WINDOW, Sample, Vector, differentiate_followed, differentiate_runs, is_usable,
};
use crate::project::{Mark, Project, TrackedObject};
use std::collections::BTreeMap;

/// The scatter of this many points in a row shows how good tracking or clicking was.
pub(super) const ENOUGH: usize = NOISE_WINDOW;

/// How far tracking can understate its own errors; see `track::Fix::cov`.
const UNDERSTATED: f64 = 3.0;

pub(super) struct Used {
    pub points: Vec<Point>,
    /// Marks that could not be placed on the axes.
    pub misplaced: usize,
}

/// A mark in real units, with an error of its own.
#[derive(Clone, Copy)]
pub(super) struct Point {
    pub frame: usize,
    pub mark: Mark,
    /// `None` if it shares its error with no other.
    pub run: Option<u32>,
    pub sample: Sample,
}

/// Whether the user wants a frame.
pub(super) fn is_wanted(project: &Project, object: &TrackedObject, frame: usize) -> bool {
    project.is_wanted(object, frame)
}

/// The marks the user left out of the part of the video that is used.
pub(super) fn left_out(
    project: &Project,
    object: &TrackedObject,
    mapping: &Mapping,
) -> Vec<LeftOut> {
    let zero = project.zero();
    let marks = object.marks.iter().filter(|(frame, _)| {
        project.range.is_none_or(|range| range.uses(**frame)) && object.left_out.contains(frame)
    });
    let shown = marks.map(|(frame, mark)| LeftOut {
        frame: *frame,
        video_time: mark.time,
        time: (mark.time - zero.time) * project.time_scale(),
        place: mapping.to_world(mark.pixel),
        by_hand: mark.run.is_none(),
    });
    shown
        .filter(|point| (point.time + point.place.x + point.place.y).is_finite())
        .collect()
}

/// The marks to use, in order of time.
pub(super) fn used(project: &Project, object: &TrackedObject, mapping: &Mapping) -> Used {
    let wanted: Vec<(usize, Mark)> = object
        .marks
        .iter()
        .filter(|(frame, _)| is_wanted(project, object, **frame))
        .map(|(frame, mark)| (*frame, *mark))
        .collect();
    let zero = project.zero();
    let mut latest = f64::NEG_INFINITY;
    let mut points = Vec::new();
    for (frame, (mark, run)) in wanted.iter().map(|(f, _)| *f).zip(own_errors(&wanted)) {
        let sample = Sample {
            time: (mark.time - zero.time) * project.time_scale(),
            position: mapping.to_world(mark.pixel),
            cov: mapping.covariance(mark.pixel, mark.cov),
        };
        // Later steps drop what they cannot use, which would shift the rows.
        if is_usable(&sample) && sample.time > latest {
            latest = sample.time;
            points.push(Point {
                frame,
                mark,
                run,
                sample,
            });
        }
    }
    Used {
        misplaced: wanted.len() - points.len(),
        points,
    }
}

/// Each mark with the error that is its own, and the run it shares another with.
fn own_errors(marks: &[(usize, Mark)]) -> Vec<(Mark, Option<u32>)> {
    let mut sizes: BTreeMap<u32, usize> = BTreeMap::new();
    for run in marks.iter().filter_map(|(_, m)| m.run) {
        *sizes.entry(run).or_default() += 1;
    }
    let short = sizes.values().all(|n| *n < ENOUGH);
    // The latest error seen in each run, going backwards.
    let mut following: BTreeMap<u32, Cov2> = BTreeMap::new();
    let mut found: Vec<(Mark, Option<u32>)> = marks
        .iter()
        .rev()
        .map(|(_, mark)| {
            // The only mark used from its run shares its click with no other, so it
            // is as uncertain as a place put by hand.
            let run = mark.run.filter(|run| sizes[run] > 1);
            if run.is_none() && mark.run.is_some() {
                let cov = plus(mark.cov, Cov2::round(CLICK_SIGMA));
                return (Mark { cov, ..*mark }, None);
            }
            let known = Some(mark.cov).filter(|cov| *cov != Cov2::default());
            // The clicked place is where its run counts from, so tracking gives it no
            // error. It is no better than the next.
            let cov = known.or_else(|| following.get(&run?).copied());
            if let (Some(run), Some(cov)) = (run, known) {
                following.insert(run, cov);
            }
            let cov = match cov {
                Some(cov) if run.is_some() && short => times(cov, UNDERSTATED * UNDERSTATED),
                Some(cov) => cov,
                None => Cov2::round(CLICK_SIGMA),
            };
            (Mark { cov, ..*mark }, run)
        })
        .collect();
    found.reverse();
    found
}

fn plus(a: Cov2, b: Cov2) -> Cov2 {
    Cov2 {
        xx: a.xx + b.xx,
        xy: a.xy + b.xy,
        yy: a.yy + b.yy,
    }
}

/// The error of a place in pixels, as far as it means anything.
fn hundredths(cov: Cov2) -> f64 {
    (100.0 * cov.sigma_max()).round() / 100.0
}

fn times(cov: Cov2, k: f64) -> Cov2 {
    Cov2 {
        xx: k * cov.xx,
        xy: k * cov.xy,
        yy: k * cov.yy,
    }
}

/// Speeds and accelerations, never worked out across a step between two runs or across a
/// bounce.
pub(super) fn rows(
    project: &Project,
    object: &TrackedObject,
    points: &[Point],
    mapping: &Mapping,
) -> Vec<Row> {
    // Places put by hand share nothing, so together they count as one run. They are
    // so much rougher than tracking that each kind is judged by itself.
    let mut runs: BTreeMap<(Option<u32>, usize), Vec<&Point>> = BTreeMap::new();
    let sides = split::sides(object, points.iter().map(|point| point.frame));
    for (point, side) in points.iter().zip(sides) {
        runs.entry((point.run, side)).or_default().push(point);
    }
    let (by_hand, followed): (Vec<_>, Vec<_>) =
        runs.into_iter().partition(|((run, _), _)| run.is_none());
    // Clicking is as good on both sides of a bounce, so one of them can show it.
    let judged = by_hand.iter().any(|(_, places)| places.len() >= ENOUGH);
    let mut rows = Vec::with_capacity(points.len());
    for (kind, is_followed) in [(by_hand, false), (followed, true)] {
        let kind: Vec<Vec<&Point>> = kind.into_iter().map(|(_, points)| points).collect();
        let samples: Vec<Vec<Sample>> = kind
            .iter()
            .map(|run| run.iter().map(|p| p.sample).collect())
            .collect();
        let states = if is_followed {
            differentiate_followed(&samples, project.window)
        } else {
            differentiate_runs(&samples, project.window)
        };
        for (point, state) in kind.concat().into_iter().zip(states.concat()) {
            rows.push(Row {
                frame: point.frame,
                video_time: point.mark.time,
                state,
                by_hand: point.mark.run.is_none(),
                assumed: (point.run.is_none() && !judged).then(|| hundredths(point.mark.cov)),
                to_check: object.is_to_check(point.frame),
                run: point.run,
                click: point
                    .run
                    .map_or_else(Vector::default, |_| click_error(mapping, &point.mark)),
            });
        }
    }
    rows.sort_by_key(|row| row.frame);
    rows
}
