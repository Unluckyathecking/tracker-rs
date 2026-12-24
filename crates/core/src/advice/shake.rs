//! A camera that shook, seen in two objects at once. Two marks on one thing move
//! together as well, so the user is asked which it is.

use super::motion::{Curve, Spot, median};
use super::{Fix, Note, is_wanted};
use crate::geom::Point;
use crate::project::{Mark, Project, TrackedObject};
use std::collections::BTreeMap;

pub fn note(project: &Project, object: &TrackedObject) -> Option<Note> {
    let this = wobble(project, object);
    let mut others = project.objects.iter().filter(|other| *other != object);
    let frame = others.find_map(|other| shared(&this, &wobble(project, other)))?;
    Some(Note {
        text: "Two objects wobble together. Unless they are joined, the camera may have shaken. \
               Look at something in the video that stays still. If it wobbles too, film again \
               with the camera on something firm."
            .into(),
        frame: Some(frame),
        fix: Fix::Look,
    })
}

/// How far each mark is from a smooth path through its neighbours, in pixels.
fn wobble(project: &Project, object: &TrackedObject) -> BTreeMap<usize, Point> {
    let marks: Vec<(usize, Mark)> = object
        .marks
        .iter()
        .filter(|(frame, _)| is_wanted(project, object, **frame))
        .map(|(frame, mark)| (*frame, *mark))
        .collect();
    let five = marks.windows(5).filter_map(|five| {
        let one_run = five[0].1.run.is_some() && five.iter().all(|m| m.1.run == five[0].1.run);
        let spots = [0, 1, 2, 3, 4].map(|k| Spot {
            time: five[k].1.time,
            place: five[k].1.pixel,
        });
        let curve = Curve::through(&spots, true).filter(|_| one_run)?;
        Some((five[2].0, spots[2].place - curve.at(spots[2].time)))
    });
    five.collect()
}

/// The frame of the largest wobble that both have, if they mostly wobble as one.
fn shared(a: &BTreeMap<usize, Point>, b: &BTreeMap<usize, Point>) -> Option<usize> {
    const LEAST: usize = 12;
    /// Pixels. Smaller ones do no harm.
    const SEEN: f64 = 0.3;
    const TOGETHER: f64 = 3.0;
    let both: Vec<(usize, f64, f64)> = a
        .iter()
        .filter_map(|(frame, a)| {
            let b = b.get(frame)?;
            Some((*frame, (*a + *b).length() / 2.0, (*a - *b).length() / 2.0))
        })
        .collect();
    let mut same: Vec<f64> = both.iter().map(|m| m.1).collect();
    let mut different: Vec<f64> = both.iter().map(|m| m.2).collect();
    // Objects let go or struck at the same moment only do so in a few frames.
    let (same, different) = (median(&mut same), median(&mut different));
    if both.len() < LEAST || same < SEEN || same < TOGETHER * different {
        return None;
    }
    both.iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|worst| worst.0)
}
