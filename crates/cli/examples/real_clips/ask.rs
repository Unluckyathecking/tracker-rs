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

/// How far the middle may be from the object's, in radii, for each way of scoring. The
/// first is the limit that `score.py` has for any place. The second lets the edge be as
/// far off as an outline that is only just large enough. It was fixed before any scoring
/// with it, but not blind: the offsets of seven drops had been seen, 0.05 to 0.45 radii.
const RULES: [(&str, f64); 2] = [("chosen", 0.5), ("close", 1.0 - CLOSE)];

fn is_right(outline: &Object, middle: Point, size: f64, reach: f64) -> bool {
    outline.centre.distance(middle) <= reach * size
        && (CLOSE..=1.0 / CLOSE).contains(&(outline.radius / size))
}

/// Save what was offered. The answer is the same trial with the right outline given,
/// once for each way of scoring that finds one.
pub fn choose(trial: &Trial, choices: &[Object], out: &Path) -> Result<Vec<Trial>> {
    let size = size(&trial.name);
    let mut text = String::from("x,y,radius,off,chosen,close\n");
    for o in choices {
        let [right, close] = RULES.map(|(_, r)| u8::from(is_right(o, trial.click, size, r)));
        let (x, y) = (o.centre.x, o.centre.y);
        let off = o.centre.distance(trial.click) / size;
        writeln!(
            text,
            "{x:.2},{y:.2},{:.2},{off:.3},{right},{close}",
            o.radius
        )?;
    }
    std::fs::write(out.join(format!("{}-offered.csv", trial.name)), text)?;
    let off = |o: &Object| (o.radius / size).ln().abs();
    let best = |(rule, reach)| {
        choices
            .iter()
            .filter(|o| is_right(o, trial.click, size, reach))
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .map(|o| Trial {
                name: format!("{}-{rule}", trial.name),
                click: o.centre,
                radius: Some(o.radius),
                check_times: false,
                ..trial.clone()
            })
    };
    Ok(RULES.into_iter().filter_map(best).collect())
}

/// The outline a student would choose: one that fits by the stricter way of scoring.
pub fn by_eye(choices: &[Object], middle: Point, size: f64) -> Option<Object> {
    let off = |o: &Object| (o.radius / size).ln().abs();
    choices
        .iter()
        .filter(|o| is_right(o, middle, size, 1.0 - CLOSE))
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .copied()
}
