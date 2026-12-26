//! The places of an object as they were measured, for lines that are fitted here.

use crate::model::{Listed, Session};
use std::collections::BTreeMap;
use tracker_core::analysis::{Analysis, Row};
use tracker_core::geom::{Cov2, Point};
use tracker_core::kinematics::Sample;

/// Where an object was seen in one frame, in real units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub frame: usize,
    /// The error is the place's own. It leaves out that of the scale, and that of the
    /// click it was followed from.
    pub sample: Sample,
    /// Places with the same number share the error of one click, so it moves them all
    /// alike. `None` for a place put by hand.
    pub run: Option<u32>,
}

/// What the table is made from, for any object with points.
pub fn analysis<'a>(session: &'a Session, object: &Listed) -> Option<&'a Analysis> {
    if session.chosen_object().number == object.number {
        return Some(session.analysis());
    }
    let mut others = session.other_analyses();
    let found = others.find(|(other, _)| other.number == object.number);
    found.map(|(_, analysis)| analysis)
}

/// The places in the table, in order of time. The table gives each the scatter of its
/// neighbours, so the errors here come from the marks.
pub fn seen(session: &Session, object: &Listed) -> Result<Vec<Seen>, String> {
    let project = session.project();
    let mapping = project.mapping().map_err(|why| why.to_string())?;
    let click = Cov2::round(project.calibration.click_error());
    let marks = &project.objects[object.place].marks;
    let rows = analysis(session, object).map_or(&[][..], |analysis| &analysis.rows);
    // The latest error seen in each run, going backwards.
    let mut next: BTreeMap<u32, Cov2> = BTreeMap::new();
    let mut error = |row: &Row| {
        let mark = marks[&row.frame];
        match (mark.run, row.run) {
            // Nobody clicks better than that, whatever a file says.
            (None, _) => Cov2 {
                xx: mark.cov.xx.max(click.xx),
                yy: mark.cov.yy.max(click.yy),
                ..mark.cov
            },
            // The only place of its run shares its click with no other.
            (Some(_), None) => mark.cov + click,
            // A run counts from its click, which has no error then. It is no better than
            // the next.
            (Some(run), _) if mark.cov == Cov2::default() => {
                next.get(&run).copied().unwrap_or(click)
            }
            (Some(run), _) => {
                next.insert(run, mark.cov);
                mark.cov
            }
        }
    };
    let mut seen: Vec<Seen> = Vec::with_capacity(rows.len());
    for row in rows.iter().rev() {
        let place = row.state.position;
        seen.push(Seen {
            frame: row.frame,
            sample: Sample {
                time: row.state.time,
                position: Point::new(place.x.value, place.y.value),
                cov: mapping.covariance(marks[&row.frame].pixel, error(row)),
            },
            run: row.run,
        });
    }
    seen.reverse();
    Ok(seen)
}
