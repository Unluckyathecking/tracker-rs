//! The things measured in a Tracker file: its point masses and calibration sticks.

use super::xml::{Object, items, numbered};
use super::{ImportError, counted, damaged, named, refused};
use crate::geom::Point;
use crate::project::{cleaned, quoted};
use std::collections::{BTreeMap, BTreeSet};

const POINT_MASS: &str = "org.opensourcephysics.cabrillo.tracker.PointMass";
const TAPE: &str = "org.opensourcephysics.cabrillo.tracker.TapeMeasure";
/// These only draw the axes, which are kept elsewhere in the file.
const AXES: &str = "org.opensourcephysics.cabrillo.tracker.CoordAxes";

/// How a track is drawn, and whether it can be moved.
const LOOKS: [&str; 5] = ["footprint", "visible", "trail", "locked", "number_formats"];
/// Always the same frames as the points in the files seen. No public page says more.
const KEY_FRAMES: &str = "keyFrames";
const READ: [&str; 4] = ["name", "color", "mass", "framedata"];

/// More than anyone would mark.
const MOST_BODIES: usize = 1000;

/// A point mass.
#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    /// In whatever unit the file uses.
    pub mass: Option<f64>,
    pub colour: Option<[u8; 3]>,
    /// In pixels, by frame of the video, counting from 0.
    pub points: BTreeMap<usize, Point>,
}

/// A line of known length, in the file's unit.
#[derive(Clone, Debug)]
pub struct Stick {
    pub a: Point,
    pub b: Point,
    pub length: f64,
}

impl Stick {
    pub fn pixels(&self) -> f64 {
        self.a.distance(self.b)
    }
}

#[derive(Default)]
pub struct Tracks {
    pub bodies: Vec<Body>,
    pub sticks: Vec<Stick>,
    /// Names of parts of the point masses that this program does not know.
    unknown: BTreeSet<String>,
    kinds: BTreeSet<String>,
    others: usize,
    tapes: usize,
    moving: usize,
}

pub fn read(panel: Object) -> Result<Tracks, ImportError> {
    let mut tracks = Tracks::default();
    let list = panel.property("tracks")?;
    for track in list.into_iter().flat_map(items) {
        match track.class() {
            POINT_MASS => {
                let body = body(track, &mut tracks.unknown)?;
                tracks.bodies.push(body);
            }
            TAPE if track.is_true("stickmode")? => match stick(track)? {
                Some(stick) => tracks.sticks.push(stick),
                None => tracks.moving += 1,
            },
            TAPE => tracks.tapes += 1,
            AXES => {}
            _ => {
                tracks.kinds.insert(quoted(&cleaned(track.kind())));
                tracks.others += 1;
            }
        }
        if tracks.bodies.len() > MOST_BODIES {
            return Err(refused("It has far too many point masses."));
        }
    }
    Ok(tracks)
}

impl Tracks {
    /// What was not used, if `used` of the sticks were.
    pub fn left_out(&self, used: usize) -> Vec<String> {
        let some = |n: usize, thing: &str| (n > 0).then(|| format!("{}.", counted(n, thing)));
        let others = (self.others > 0).then(|| {
            format!(
                "{} of a kind that this program does not have: {}.",
                counted(self.others, "track"),
                named(&self.kinds)
            )
        });
        [
            some(self.sticks.len() - used, "calibration stick"),
            some(self.moving, "calibration stick that changes"),
            some(self.tapes, "measuring tape"),
            others,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn warning(&self) -> Option<String> {
        (!self.unknown.is_empty()).then(|| {
            format!(
                "The point masses have parts that this program does not know: {}. Check that the \
                 points lie on the objects.",
                named(&self.unknown)
            )
        })
    }
}

fn body(track: Object, unknown: &mut BTreeSet<String>) -> Result<Body, ImportError> {
    let is_known = |name: &str| LOOKS.contains(&name) || READ.contains(&name) || name == KEY_FRAMES;
    unknown.extend(track.unknown(is_known));
    let name = cleaned(track.text("name")?.unwrap_or("Unnamed"));
    let mut points = BTreeMap::new();
    for (frame, node) in numbered(track.property("framedata")?)? {
        let nowhere = || {
            let name = quoted(&name);
            damaged(format!(
                "The point of {name} in frame {frame} has no place."
            ))
        };
        let place = Object::inside(node).ok_or_else(nowhere)?;
        unknown.extend(place.unknown(|name| matches!(name, "x" | "y")));
        let (Some(x), Some(y)) = (place.number("x")?, place.number("y")?) else {
            return Err(nowhere());
        };
        points.insert(frame, Point::new(x, y));
    }
    Ok(Body {
        mass: track.number("mass")?,
        colour: colour(track)?,
        name,
        points,
    })
}

fn colour(track: Object) -> Result<Option<[u8; 3]>, ImportError> {
    let Some(colour) = track.object("color")? else {
        return Ok(None);
    };
    let part = |name| -> Result<Option<u8>, ImportError> {
        Ok(colour.whole(name)?.and_then(|n| u8::try_from(n).ok()))
    };
    let parts = [part("red")?, part("green")?, part("blue")?];
    let [Some(red), Some(green), Some(blue)] = parts else {
        return Ok(None);
    };
    Ok(Some([red, green, blue]))
}

/// A calibration stick that stays in one place and keeps its length.
fn stick(track: Object) -> Result<Option<Stick>, ImportError> {
    let ends = numbered(track.property("framedata")?)?;
    let lengths = numbered(track.property("worldlengths")?)?;
    let (Some(ends), Some(length)) = (only(ends), only(lengths)) else {
        return Ok(None);
    };
    let Some(ends) = Object::inside(ends) else {
        return Ok(None);
    };
    let length = length
        .text()
        .and_then(|text| text.trim().parse::<f64>().ok());
    let numbers = [
        ends.number("x1")?,
        ends.number("y1")?,
        ends.number("x2")?,
        ends.number("y2")?,
        length.filter(|length| length.is_finite() && *length > 0.0),
    ];
    let [Some(x1), Some(y1), Some(x2), Some(y2), Some(length)] = numbers else {
        return Ok(None);
    };
    Ok(Some(Stick {
        a: Point::new(x1, y1),
        b: Point::new(x2, y2),
        length,
    }))
}

fn only<T>(list: BTreeMap<usize, T>) -> Option<T> {
    let mut values = list.into_values();
    let first = values.next()?;
    values.next().is_none().then_some(first)
}
