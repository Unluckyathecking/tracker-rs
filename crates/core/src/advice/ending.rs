//! An object that left the picture before the video ended. The notes of an analysis say
//! when one was lost in any other way.

use super::{Fix, Note, is_wanted};
use crate::analysis::Analysis;
use crate::geom::Point;
use crate::project::{Mark, Project, TrackedObject};

/// Frames without the object before anything is said. One or two at the very end
/// cost nothing.
const LEAST: usize = 3;

pub fn note(project: &Project, object: &TrackedObject, analysis: &Analysis) -> Option<Note> {
    let last = analysis.rows.last()?.frame;
    let missed: Vec<usize> = object
        .missed
        .range(last + 1..)
        .copied()
        .filter(|frame| is_wanted(project, object, *frame))
        .collect();
    let first = *missed.first().filter(|_| missed.len() >= LEAST)?;
    let side = side(project, object, last, first)?;
    Some(Note {
        text: format!(
            "The object left the picture at the {side} after frame {last}, so the points stop \
             there."
        ),
        frame: Some(last),
        fix: Fix::EndAt(last),
    })
}

/// The edge that the object would be crossing by the first frame without it.
fn side(
    project: &Project,
    object: &TrackedObject,
    last: usize,
    missed: usize,
) -> Option<&'static str> {
    let mut back = object.marks.range(..=last).rev();
    let (_, now) = back.next()?;
    let (before, then) = back.next()?;
    let moved = (now.pixel - then.pixel) * (1.0 / (last - before) as f64);
    let place = now.pixel + moved * (missed - last) as f64;
    let (w, h) = (project.clip.width as f64, project.clip.height as f64);
    let Mark { radius, .. } = *now;
    let Point { x, y } = place;
    [
        (x - radius, moved.x < 0.0, "left"),
        (w - x - radius, moved.x > 0.0, "right"),
        (y - radius, moved.y < 0.0, "top"),
        (h - y - radius, moved.y > 0.0, "bottom"),
    ]
    .into_iter()
    .filter(|(room, towards, _)| *room < 0.0 && *towards)
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, _, name)| name)
}
