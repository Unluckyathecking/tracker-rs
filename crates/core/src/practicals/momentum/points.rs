//! The points of an object as they were measured, for lines that are fitted here.

use super::Object;
use crate::geom::{Cov2, Point};
use crate::kinematics::Sample;
use crate::project::{Mark, Project};
use std::collections::BTreeMap;

/// Where an object was seen in one frame, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub frame: usize,
    /// The error is the point's own, without that of the scale.
    pub sample: Sample,
    /// How far off a click can be here, in metres.
    pub click: f64,
    pub is_followed: bool,
    /// Places with the same number share the error of one click.
    pub run: Option<u32>,
}

/// The points in the `shared` frames. The table gives each the scatter of its neighbours, so
/// the errors here come from the marks.
pub fn places(
    project: &Project,
    object: &Object<'_>,
    shared: &[usize],
    metres: f64,
) -> Result<Vec<Place>, String> {
    let mapping = project.mapping().map_err(|why| why.to_string())?;
    let click = Cov2::round(project.calibration.click_error());
    let marks = &project.objects[object.place].marks;
    let rows = object.analysis.rows.iter();
    let rows = rows.filter(|row| shared.binary_search(&row.frame).is_ok());
    let places = rows.filter_map(|row| {
        let mark = marks.get(&row.frame)?;
        let place = row.state.position;
        let cov = mapping.covariance(mark.pixel, error(marks, row.frame, mark, click));
        let square = metres * metres;
        Some(Place {
            frame: row.frame,
            sample: Sample {
                time: row.state.time,
                position: Point::new(place.x.value, place.y.value) * metres,
                cov: Cov2 {
                    xx: cov.xx * square,
                    xy: cov.xy * square,
                    yy: cov.yy * square,
                },
            },
            click: mapping.covariance(mark.pixel, click).sigma_max() * metres,
            is_followed: mark.run.is_some(),
            run: row.run,
        })
    });
    Ok(places.collect())
}

/// In pixels. It is never nothing, as a line would then have to go through that point.
fn error(marks: &BTreeMap<usize, Mark>, frame: usize, mark: &Mark, click: Cov2) -> Cov2 {
    match mark.run {
        // Nobody clicks better than that, whatever a file says.
        None => Cov2 {
            xx: mark.cov.xx.max(click.xx),
            yy: mark.cov.yy.max(click.yy),
            ..mark.cov
        },
        // A run counts from its click, which has no error then. It is no better than the next.
        Some(run) if mark.is_click() => {
            let mut later = marks.range(frame + 1..).map(|(_, mark)| mark);
            let next = later.find(|mark| mark.run == Some(run) && !mark.is_click());
            next.map_or(click, |mark| mark.cov)
        }
        Some(_) => mark.cov,
    }
}
