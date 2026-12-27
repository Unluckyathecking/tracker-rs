//! Which marks are used, and how certain each one is.

use super::smear::{Smear, smears};
use super::{LeftOut, Row, click_error, place_error};
use crate::calibration::Mapping;
use crate::geom::Cov2;
use crate::kinematics::{
    Errors, MIN_WINDOW, Moment, NOISE_WINDOW, Sample, Track, Vector, is_usable,
};
use crate::measure::is_in_view;
use crate::project::{Bounce, Mark, Project, TrackedObject, is_inside, part_of};
use std::collections::BTreeMap;

/// The scatter of this many points in a row shows how good tracking or clicking was.
pub(super) const ENOUGH: usize = NOISE_WINDOW;

/// How far tracking can understate its own errors; see `track::Fix::cov`.
pub(super) const UNDERSTATED: f64 = 3.0;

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
    let (zero, click) = (project.zero(), mapping.click_error());
    let mut latest = f64::NEG_INFINITY;
    let mut points = Vec::new();
    for (frame, (mark, run)) in
        wanted
            .iter()
            .map(|(f, _)| *f)
            .zip(own_errors(&wanted, click, &object.bounces))
    {
        let sample = Sample {
            time: (mark.time - zero.time) * project.time_scale(),
            position: mapping.to_world(mark.pixel),
            cov: mapping.covariance(mark.pixel, mark.cov),
        };
        // Later steps drop what they cannot use, which would shift the rows.
        // Past the horizon of a tilted plane, a place would only seem to be somewhere.
        let is_seen = is_in_view(mapping, mark.pixel);
        if is_seen && is_usable(&sample) && sample.time > latest {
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

/// The error of a mark apart from any click that it was followed from. `click` is the error
/// of one, and no place put by hand is better than that, whatever its file says.
pub(super) fn own_error(mark: &Mark, click: f64) -> Cov2 {
    if mark.run.is_some() {
        return mark.cov;
    }
    let Cov2 { xx, xy, yy } = mark.cov;
    let least = click * click;
    // Not `max`, which would make an error of one that is not a number.
    let raised = |error: f64| if error < least { least } else { error };
    Cov2 {
        xx: raised(xx),
        xy,
        yy: raised(yy),
    }
}

/// Each mark with the error that is its own, and the run it shares another with.
fn own_errors(marks: &[(usize, Mark)], click: f64, bounces: &[Bounce]) -> Vec<(Mark, Option<u32>)> {
    let mut sizes: BTreeMap<u32, usize> = BTreeMap::new();
    // No scatter is judged across a bounce.
    let mut pieces: BTreeMap<(u32, usize), usize> = BTreeMap::new();
    for (frame, run) in marks.iter().filter_map(|(f, m)| Some((*f, m.run?))) {
        *sizes.entry(run).or_default() += 1;
        let part = part_of(bounces, frame);
        if !is_inside(part) {
            *pieces.entry((run, part)).or_default() += 1;
        }
    }
    let short = pieces.values().all(|n| *n < ENOUGH);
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
                let cov = plus(mark.cov, Cov2::round(click));
                return (Mark { cov, ..*mark }, None);
            }
            let known = Some(own_error(mark, click)).filter(|cov| *cov != Cov2::default());
            // The clicked place is where its run counts from, so tracking gives it no
            // error. It is no better than the next.
            let cov = known.or_else(|| following.get(&run?).copied());
            if let (Some(run), Some(cov)) = (run, known) {
                following.insert(run, cov);
            }
            let cov = match cov {
                Some(cov) if run.is_some() && short => times(cov, UNDERSTATED * UNDERSTATED),
                Some(cov) => cov,
                None => Cov2::round(click),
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
pub(super) fn in_hundredths(error: f64) -> f64 {
    (100.0 * error).round() / 100.0
}

fn times(cov: Cov2, k: f64) -> Cov2 {
    Cov2 {
        xx: k * cov.xx,
        xy: k * cov.xy,
        yy: k * cov.yy,
    }
}

/// The points of one run on one side of any bounce, in order of time, or one point between the
/// sides.
struct Piece<'a> {
    part: usize,
    points: Vec<&'a Point>,
}

/// Places put by hand or followed ones, ready for their speeds. Each kind is judged by itself.
pub(super) struct Motion<'a> {
    pieces: Vec<Piece<'a>>,
    track: Track,
    is_followed: bool,
}

impl<'a> Motion<'a> {
    fn new(pieces: Vec<Piece<'a>>, is_followed: bool, window: usize) -> Self {
        let samples = |piece: &Piece| piece.points.iter().map(|p| p.sample).collect();
        let samples: Vec<Vec<Sample>> = pieces.iter().map(samples).collect();
        let changed = (1..pieces.len()).filter(|k| pieces[*k].part != pieces[k - 1].part);
        let errors = if is_followed {
            Errors::Followed
        } else {
            Errors::All
        };
        Self {
            track: Track::new(&samples, &changed.collect::<Vec<_>>(), window, errors),
            pieces,
            is_followed,
        }
    }

    /// Whether a part of the motion has a curve anywhere.
    pub fn has_curve(&self, part: usize) -> bool {
        let mut pieces = self.pieces.iter();
        pieces.any(|piece| piece.part == part && piece.points.len() >= MIN_WINDOW)
    }

    /// The motion at a moment that no point has, by the points of one part of the motion that
    /// are nearest to it, with the last or the first of those. None if there are too few, or
    /// if they are too far away.
    pub fn beyond(&self, part: usize, time: f64) -> Option<(Moment, &'a Point)> {
        let away = |point: &Point| (point.sample.time - time).abs();
        let nearest = |piece: &Piece<'a>| {
            let ends = [*piece.points.first()?, *piece.points.last()?];
            ends.into_iter().min_by(|a, b| away(a).total_cmp(&away(b)))
        };
        let pieces = self.pieces.iter().enumerate();
        let ends = pieces
            .filter(|(_, piece)| piece.part == part)
            .filter_map(|(k, piece)| Some((self.track.beyond(k, time)?, nearest(piece)?)));
        ends.min_by(|a, b| away(a.1).total_cmp(&away(b.1)))
    }
}

/// The two kinds of places of an object, those put by hand first.
///
/// Places put by hand share nothing, so together they count as one run. They are so much
/// rougher than tracking that each kind is judged by itself.
pub(super) fn motions<'a>(
    project: &Project,
    object: &TrackedObject,
    points: &'a [Point],
) -> [Motion<'a>; 2] {
    /// The run and the part that points are in, and the frame of one that is alone.
    type Place = (Option<u32>, usize, Option<usize>);
    type Found<'a> = (Place, Vec<&'a Point>);
    let mut pieces: BTreeMap<Place, Vec<&Point>> = BTreeMap::new();
    for point in points {
        let part = part_of(&object.bounces, point.frame);
        // No curve goes through the points between the sides, so each is by itself.
        let alone = is_inside(part).then_some(point.frame);
        let place = (point.run, part, alone);
        pieces.entry(place).or_default().push(point);
    }
    let (by_hand, followed): (Vec<_>, Vec<_>) =
        pieces.into_iter().partition(|((run, ..), _)| run.is_none());
    let motion = |pieces: Vec<Found<'a>>, is_followed| {
        let piece = |((_, part, _), points)| Piece { part, points };
        let pieces = pieces.into_iter().map(piece).collect();
        Motion::new(pieces, is_followed, project.window)
    };
    [motion(by_hand, false), motion(followed, true)]
}

/// Speeds and accelerations, never worked out across a step between two runs or across a
/// bounce.
pub(super) fn rows(
    object: &TrackedObject,
    points: &[Point],
    motions: &[Motion],
    mapping: &Mapping,
) -> Vec<Row> {
    let mut rows = Vec::with_capacity(points.len());
    for motion in motions {
        let judged = motion.pieces.iter().any(|p| p.points.len() >= ENOUGH);
        for (piece, states) in motion.pieces.iter().zip(motion.track.states()) {
            let smears = match motion.is_followed {
                true => smears(&piece.points, mapping),
                false => vec![Smear::default(); piece.points.len()],
            };
            for ((point, state), smear) in piece.points.iter().zip(states).zip(smears) {
                rows.push(Row {
                    frame: point.frame,
                    video_time: point.mark.time,
                    state,
                    by_hand: point.mark.run.is_none(),
                    assumed: (point.run.is_none() && !judged)
                        .then(|| in_hundredths(point.mark.cov.sigma_max())),
                    to_check: object.is_to_check(point.frame),
                    run: point.run,
                    part: piece.part,
                    click: point
                        .run
                        .map_or_else(Vector::default, |_| click_error(mapping, &point.mark)),
                    given: place_error(mapping, point.mark.pixel, point.mark.cov),
                    smear,
                });
            }
        }
    }
    rows.sort_by_key(|row| row.frame);
    rows
}
