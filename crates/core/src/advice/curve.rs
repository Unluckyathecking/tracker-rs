//! A fitted curve with too few points, or one that does not follow them.
//!
//! No other curve is suggested, as that would say what kind of motion it is. Nor is a
//! part to fit, as that invites leaving out points that are awkward but right.

use super::motion::{Spot, pixel_size, scatter, thinned};
use super::{Fix, Note};
use crate::analysis::{Analysis, Row};
use crate::fit::{Fit, FitError, Model};
use crate::geom::Point;
use crate::project::{Axis, FitChoice, Project, TrackedObject};
use std::collections::BTreeMap;

/// Points beyond one for each unknown that a curve needs to show if it is right.
const SPARE: usize = 3;

pub fn note(project: &Project, object: &TrackedObject, analysis: &Analysis) -> Option<Note> {
    let choice = object.fit?;
    let (from, to) = choice.between.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
    let rows: Vec<&Row> = analysis
        .rows
        .iter()
        .filter(|row| (from..=to).contains(&row.video_time))
        .collect();
    let needed = choice.model.parameters().len() + SPARE;
    if rows.len() < needed {
        return few(project, object, analysis, choice, rows.len());
    }
    let used = Analysis {
        rows: thinned(rows.clone()).into_iter().copied().collect(),
        unit: analysis.unit.clone(),
        scale_error: analysis.scale_error,
        ..Analysis::default()
    };
    match used.fit(choice) {
        Ok(fit) => wrong(project, object, &used, choice, &fit),
        Err(FitError::TooFewPoints(_)) => few(project, object, analysis, choice, rows.len()),
        // The error says it already.
        Err(FitError::Undetermined | FitError::BadPoint) => None,
    }
}

fn few(
    project: &Project,
    object: &TrackedObject,
    analysis: &Analysis,
    choice: FitChoice,
    count: usize,
) -> Option<Note> {
    let last = analysis.rows.last()?.frame;
    let next = last + project.range.map_or(1, |range| range.step.get());
    let end = project.range.map_or(usize::MAX, |range| range.end);
    let free = next < project.clip.frames && next <= end && !object.missed.contains(&next);
    let (todo, fix) = if choice.between.is_some() && analysis.rows.len() > count {
        ("Use more of the points", Fix::FitAll)
    } else if free {
        ("Follow the object for longer", Fix::Click(next))
    } else {
        ("Film again with more frames a second", Fix::FilmAgain)
    };
    let points = if count == 1 { "point is" } else { "points are" };
    Some(Note {
        text: format!(
            "{count} {points} too few to show whether {} is right. {todo}.",
            named(choice.model)
        ),
        frame: Some(last),
        fix,
    })
}

/// Where the points are furthest from a curve that is far enough off to see on a graph.
/// The fit itself says that it misses them.
fn wrong(
    project: &Project,
    object: &TrackedObject,
    used: &Analysis,
    choice: FitChoice,
    fit: &Fit,
) -> Option<Note> {
    let rows: Vec<&Row> = used.rows.iter().collect();
    let spots = along(&rows, choice.axis);
    let pixel = pixel_size(project, object, rows[rows.len() / 2])?;
    let usual = (4.0 * typical_scatter(&rows, choice.axis))
        .max(0.5 * pixel)
        .max(0.025 * span(&spots));
    if fit.rms <= usual {
        return None;
    }
    let miss = |k: &usize| (spots[*k].place.x - fit.at(spots[*k].time)).abs();
    let worst = (0..rows.len()).max_by(|a, b| miss(a).total_cmp(&miss(b)))?;
    let frame = rows[worst].frame;
    Some(Note {
        text: format!(
            "The points are furthest from the curve at frame {frame}. Look at the video there. \
             Did the motion change?"
        ),
        frame: Some(frame),
        fix: Fix::Look,
    })
}

/// One axis, as places on a line.
fn along(rows: &[&Row], axis: Axis) -> Vec<Spot> {
    let value = |row: &Row| match axis {
        Axis::X => row.state.position.x.value,
        Axis::Y => row.state.position.y.value,
    };
    let spot = |row: &&Row| Spot {
        time: row.state.time,
        place: Point::new(value(row), 0.0),
    };
    rows.iter().map(spot).collect()
}

/// Steps between runs are not scatter.
fn typical_scatter(rows: &[&Row], axis: Axis) -> f64 {
    let mut runs: BTreeMap<Option<u32>, Vec<&Row>> = BTreeMap::new();
    for row in rows {
        runs.entry(row.run).or_default().push(row);
    }
    let longest = runs.into_values().max_by_key(Vec::len).unwrap_or_default();
    scatter(&along(&longest, axis))
}

fn span(spots: &[Spot]) -> f64 {
    let values = || spots.iter().map(|spot| spot.place.x);
    values().fold(f64::NEG_INFINITY, f64::max) - values().fold(f64::INFINITY, f64::min)
}

fn named(model: Model) -> &'static str {
    match model {
        Model::Line => "a line",
        Model::Parabola => "a parabola",
        Model::Sine => "a sine",
        Model::DampedSine => "a damped sine",
        Model::Exponential => "an exponential",
    }
}
