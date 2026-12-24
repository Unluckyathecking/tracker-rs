//! What to do when the program cannot tell which outline was clicked: note the
//! outlines it offers, and choose the right one, if it is there, as a person would.

use crate::plan::{Trial, size};
use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;
use tracker_core::follow::FollowError;
use tracker_core::geom::Point;
use tracker_core::track::Object;

/// How far from the true size an outline may be, and still be the right one.
const CLOSE: f64 = 0.75;

/// Set by the workflow when the tracker being scored can ask.
#[cfg(can_ask)]
pub fn offered(why: &FollowError) -> Option<&[Object]> {
    match why {
        FollowError::Unclear(choices) => Some(choices),
        _ => None,
    }
}

#[cfg(not(can_ask))]
pub fn offered(_: &FollowError) -> Option<&[Object]> {
    None
}

/// The middle must lie within half a radius of the object's, as in `score.py`.
fn is_right(outline: &Object, middle: Point, size: f64) -> bool {
    outline.centre.distance(middle) <= 0.5 * size
        && (CLOSE..=1.0 / CLOSE).contains(&(outline.radius / size))
}

/// Save what was offered. The answer is the same trial with the right outline given.
pub fn choose(trial: &Trial, choices: &[Object], out: &Path) -> Result<Option<Trial>> {
    let size = size(&trial.name);
    let mut text = String::from("x,y,radius,right\n");
    for o in choices {
        let right = u8::from(is_right(o, trial.click, size));
        let (x, y) = (o.centre.x, o.centre.y);
        writeln!(text, "{x:.2},{y:.2},{:.2},{right}", o.radius)?;
    }
    std::fs::write(out.join(format!("{}-offered.csv", trial.name)), text)?;
    let off = |o: &Object| (o.radius / size).ln().abs();
    let best = choices
        .iter()
        .filter(|o| is_right(o, trial.click, size))
        .min_by(|a, b| off(a).total_cmp(&off(b)));
    Ok(best.map(|o| Trial {
        name: format!("{}-chosen", trial.name),
        click: o.centre,
        radius: Some(o.radius),
        check_times: false,
        ..trial.clone()
    }))
}
