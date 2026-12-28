//! What the tool for the distance along the path saves and works out.

use super::bounce::Pass;
use crate::model::{Session, told};
use serde::{Deserialize, Serialize};
use tracker_core::analysis::Row;
use tracker_core::bodies::{Body, PathLength, path_length, path_length_followed};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{Sample, place_widening};
use tracker_core::measure::Ruler;
use tracker_core::table::{Column, Tilt, Value};

pub const KEY: &str = "travelled";

pub const NAME: &str = "Distance along the path";

const PAST_BOUNCE: &str = "At a marked bounce, the way goes on at the speed just before it until the \
     moment of the bounce, and from there at the speed just after it.";

const ACROSS_BOUNCE: &str = "At a marked bounce where the speeds or the moment are not clear, the way \
     between the points is taken as straight. It was longer if the object turned round between \
     them, and ± does not allow for that.";

/// In this many places along the track the error of the scale is looked up. It changes
/// slowly over the picture.
const PLACES: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub in_table: bool,
}

impl Settings {
    pub fn of(session: &Session) -> Result<Self, String> {
        session.part(KEY)
    }

    pub fn set_in_table(session: &mut Session, in_table: bool) -> Result<(), String> {
        // What cannot be read is not written over.
        Self::of(session)?;
        session.set_part(KEY, "distance in the table", &Self { in_table })
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Work {
    /// Since the first point, one for each row of the analysis.
    pub rows: Vec<Measured>,
    /// What to know before trusting the numbers.
    pub notes: Vec<String>,
    /// Whether something was followed, and not only clicked frame by frame.
    pub is_followed: bool,
}

impl Work {
    pub fn of(session: &Session) -> Result<Self, String> {
        let rows = &session.analysis().rows;
        if rows.len() < 3 {
            return Err(
                "A distance along the path takes three points or more. Follow the object first."
                    .into(),
            );
        }
        let window = session.project().window;
        let mut work = Self {
            is_followed: rows.iter().any(|row| row.run.is_some()),
            ..Self::default()
        };
        let mut so_far = Measured::default();
        let mut before: Option<&Row> = None;
        let passes = Pass::all(session);
        let (mut is_passed, mut is_cut) = (false, false);
        // Each click moves the places after it a little, which is no way that was gone. A curve
        // across a bounce would cut its corner.
        for piece in rows.chunk_by(|a, b| a.run == b.run && a.part == b.part) {
            let first = &piece[0];
            let is_inside = first.is_inside_bounce();
            if let Some(pass) = passes.iter().find(|p| is_inside && p.is_around(first)) {
                let until = |row: &Row| plus(so_far, pass.until(row.state.time));
                work.rows.extend(piece.iter().map(until));
                continue;
            }
            if let Some(last) = before {
                let mut ways = passes.iter();
                let gone = match ways.find(|p| (p.from, p.to) == (last.frame, first.frame)) {
                    Some(pass) => {
                        is_passed = true;
                        pass.whole()
                    }
                    None => {
                        is_cut |= last.part != first.part;
                        straight(session, last, first)
                    }
                };
                so_far = plus(so_far, gone);
            }
            before = piece.last();
            let track = piece.iter().map(sample).collect();
            let body = Body::new("The object", Measured::new(1.0, 0.0), track);
            let length = match first.run {
                _ if is_inside => None,
                Some(_) => path_length_followed(&body, window, 0.0).ok(),
                None => path_length(&body, window, 0.0).ok(),
            };
            let Some(PathLength { points, notes }) = length else {
                // Too few points to see a direction in, or the bounce is somewhere among them.
                work.rows.push(so_far);
                for pair in piece.windows(2) {
                    so_far = plus(so_far, straight(session, &pair[0], &pair[1]));
                    work.rows.push(so_far);
                }
                continue;
            };
            work.rows
                .extend(points.iter().map(|(_, length)| plus(so_far, *length)));
            so_far = work.rows.last().copied().unwrap_or(so_far);
            for note in notes {
                if !work.notes.contains(&note) {
                    work.notes.push(note);
                }
            }
        }
        let bounces = [(is_passed, PAST_BOUNCE), (is_cut, ACROSS_BOUNCE)];
        let told = bounces.into_iter().filter(|(is_so, _)| *is_so);
        work.notes.extend(told.map(|(_, note)| note.into()));
        if rows.windows(2).any(|w| w[0].run != w[1].run) {
            work.notes.push(
                "The object was clicked again on the way. The way from the last place before a \
                 new click to that click is taken as straight."
                    .into(),
            );
        }
        let scale = scale_error(session)?;
        for length in &mut work.rows {
            length.sigma = length.sigma.hypot(length.value * scale);
        }
        Ok(work)
    }
}

fn plus(a: Measured, b: Measured) -> Measured {
    Measured::new(a.value + b.value, a.sigma.hypot(b.sigma))
}

fn place(row: &Row) -> Point {
    let at = &row.state.position;
    Point::new(at.x.value, at.y.value)
}

pub fn sample(row: &Row) -> Sample {
    let at = &row.state.position;
    Sample {
        time: row.state.time,
        position: place(row),
        cov: Cov2 {
            xx: at.x.sigma.powi(2),
            xy: 0.0,
            yy: at.y.sigma.powi(2),
        },
    }
}

/// The distance between places from different clicks. Their errors make it longer on
/// average, which is taken away again.
fn straight(session: &Session, from: &Row, to: &Row) -> Measured {
    let error = |row: &Row| {
        let own = sample(row).cov.sigma_max();
        if row.run.is_none() {
            return own;
        }
        let project = session.project();
        let mark = project.objects[session.chosen_object().place]
            .marks
            .get(&row.frame);
        let click = Cov2::round(project.calibration.click_error());
        let mapping = project.mapping().ok();
        let click = mapping.zip(mark).map_or(0.0, |(mapping, mark)| {
            mapping.covariance(mark.pixel, click).sigma_max()
        });
        click.hypot(place_widening() * own)
    };
    let sigma = error(from).hypot(error(to));
    let apart = place(to).distance(place(from));
    let length = (apart * apart - 2.0 * sigma * sigma).max(0.0).sqrt();
    Measured::new(length, sigma)
}

/// How far out all lengths along the track may be together, as a fraction.
fn scale_error(session: &Session) -> Result<f64, String> {
    let project = session.project();
    if let Some(why) = session.needs_still_camera() {
        return Err(why);
    }
    if project.calibration.scale.is_none() {
        return Ok(0.0);
    }
    let ruler = Ruler::new(project).map_err(|why| why.to_string())?;
    let rows = &session.analysis().rows;
    let marks = &project.objects[session.chosen_object().place].marks;
    let every = rows.len().div_ceil(PLACES).max(1);
    let places = rows.iter().step_by(every).chain(rows.last());
    let errors = places.filter_map(|row| ruler.scale_error_at(marks.get(&row.frame)?.pixel));
    Ok(errors.fold(0.0, f64::max))
}

/// The distance with its ± and its unit.
pub fn reading(session: &Session, length: Measured) -> String {
    told(length, &session.analysis().unit)
}

/// What is done about noise, what ± stands for and what it leaves out.
pub fn about(session: &Session, work: &Work) -> Vec<String> {
    let noise = "Adding up the steps between points would give too much, because small errors \
        make a path zigzag. So only movement along the direction of travel counts, and nothing \
        while the object seems to rest.";
    let rest = match work.is_followed {
        true => {
            " It is least sure where the object rests or creeps: marks that wander there look \
             like slow movement, and can add more than ± says."
        }
        false => "",
    };
    let camera = match session.analysis().coverage().tilt {
        Tilt::NotCorrected | Tilt::Steadied { .. } => {
            "a tilted camera, movement towards the camera or away from it"
        }
        Tilt::Corrected => "movement out of the plane of the rectangle",
        Tilt::AlongRuler => "a camera turned to one side of the ruler, movement far from the ruler",
    };
    let real = match session.project().calibration.scale {
        Some(_) => " and in placing the scale",
        None => "",
    };
    vec![
        format!("{noise}{rest}"),
        format!(
            "± allows for small errors in the places of the object{real}. It does not cover \
             {camera}, a camera that shakes, or turns too quick to be seen between frames."
        ),
    ]
}

/// One entry for each point of the chosen object, once it is wanted.
pub fn columns(session: &Session, work: &Work) -> Vec<Column> {
    let mut said = vec![format!("{NAME}: counted from the first point.")];
    said.extend(session.project().distance_doubt());
    said.extend(work.notes.iter().cloned());
    said.extend(about(session, work));
    let values = work.rows.iter().map(|length| Value::measured(*length));
    let unit = &session.analysis().unit;
    vec![Column::numbers(NAME, "", unit, values).with_note(&said.join(" "))]
}
