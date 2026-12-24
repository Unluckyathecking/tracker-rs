//! Where a Tracker file puts its axes, and how large things are.
//!
//! Its origin is in pixels from the top left corner of the picture, down the picture.
//! Its scale is in pixels to one unit of length. Its angle is from the picture's x
//! axis to its own, anticlockwise, in degrees.

use super::tracks::Stick;
use super::xml::{Object, numbered};
use super::{ImportError, damaged, short};
use crate::geom::Point;
use crate::project::{cleaned, quoted};

const CLASS: &str = "org.opensourcephysics.media.core.ImageCoordSystem";
const READ: [&str; 5] = ["xorigin", "yorigin", "angle", "xscale", "yscale"];
/// Whether each part is the same all through. The numbers themselves show that.
const FLAGS: [&str; 5] = [
    "framedata",
    "fixedorigin",
    "fixedangle",
    "fixedscale",
    "locked",
];

/// How far a stick's length can be from what the scale makes of it.
const SAME_SCALE: f64 = 1e-3;

/// Characters in a unit of length.
const LONGEST_UNIT: usize = 20;

#[derive(Clone, Debug, Default)]
pub struct Axes {
    pub origin: Option<Point>,
    /// In degrees.
    pub angle: Option<f64>,
    pub scale: Option<Scaled>,
}

/// A scale that was set with a calibration stick.
#[derive(Clone, Debug)]
pub struct Scaled {
    pub stick: Stick,
    pub unit: String,
}

/// The axes in one frame.
struct Place {
    origin: Point,
    angle: f64,
    scale: (f64, f64),
}

/// The axes of a whole file, whose sticks are given. What cannot be used is added to
/// `left_out`.
pub fn read(
    panel: Object,
    sticks: &[Stick],
    left_out: &mut Vec<String>,
) -> Result<Axes, ImportError> {
    let Some(coords) = panel.object("coords")? else {
        left_out.push("The axes and the scale, because the file has none.".into());
        return Ok(Axes::default());
    };
    let places = if coords.class() == CLASS {
        places(coords)?
    } else {
        None
    };
    let Some(places) = places else {
        let why = "The axes and the scale, because they are kept in a way that this program does \
                   not know.";
        left_out.push(why.into());
        return Ok(Axes::default());
    };
    let Some(first) = places.first() else {
        return Err(damaged("Its axes are nowhere."));
    };
    let same =
        |part: fn(&Place) -> (f64, f64)| places.iter().take(1).all(|p| part(p) == part(first));
    let mut left = |what: &str| left_out.push(what.into());
    let origin = same(|p| (p.origin.x, p.origin.y)).then_some(first.origin);
    if origin.is_none() {
        left("The place of the axes, because it changes during the video.");
    }
    let angle = same(|p| (p.angle, 0.0)).then_some(first.angle);
    if angle.is_none() {
        left("The tilt of the axes, because it changes during the video.");
    }
    // No public page says whether the angle kept in the file changes with this.
    let is_unclear = angle.is_some_and(|a| a != 0.0) && panel.is_true("radians")?;
    if is_unclear {
        left("The tilt of the axes, because the file does not make clear what unit it is in.");
    }
    let scale = if same(|p| p.scale) {
        scaled(panel.text("length_unit")?, first.scale, sticks)
    } else {
        Err("The scale, because it changes during the video.".into())
    };
    Ok(Axes {
        origin,
        angle: angle.filter(|_| !is_unclear),
        scale: scale.map_err(|why| left(&why)).ok(),
    })
}

/// The axes in each frame that has its own, or `None` if they say more than is known
/// here.
fn places(coords: Object) -> Result<Option<Vec<Place>>, ImportError> {
    if coords.properties().any(|(name, _)| !FLAGS.contains(&name)) {
        return Ok(None);
    }
    let mut places = Vec::new();
    for node in numbered(coords.property("framedata")?)?.into_values() {
        let place = Object::inside(node).ok_or_else(|| damaged("Its axes are nowhere."))?;
        if place.properties().any(|(name, _)| !READ.contains(&name)) {
            return Ok(None);
        }
        let number = |name| {
            let missing = || damaged(format!("Its axes have no {}.", quoted(name)));
            place.number(name)?.ok_or_else(missing)
        };
        places.push(Place {
            origin: Point::new(number("xorigin")?, number("yorigin")?),
            angle: number("angle")?,
            scale: (number("xscale")?, number("yscale")?),
        });
    }
    Ok(Some(places))
}

/// The scale as a line of known length, or why not.
///
/// Without a stick the file has a scale but not how it was found. A line made up to
/// fit it would come with an uncertainty that is made up too.
fn scaled(unit: Option<&str>, (x, y): (f64, f64), sticks: &[Stick]) -> Result<Scaled, String> {
    if x != y || x <= 0.0 {
        return Err("The scale, because it is not the same across and up the picture.".into());
    }
    let Some(unit) = unit else {
        return Err(format!(
            "The scale. It is {} pixels to 1 unit of length, but the file does not say which unit.",
            short(x)
        ));
    };
    if unit.chars().count() > LONGEST_UNIT || !unit.chars().all(char::is_alphabetic) {
        return Err(format!(
            "The scale, because its unit of length, {}, is not one that can be used.",
            quoted(&cleaned(unit))
        ));
    }
    let fits = |stick: &&Stick| (stick.pixels() / stick.length / x - 1.0).abs() <= SAME_SCALE * 1e9;
    let stick = sticks.iter().find(fits).ok_or_else(|| {
        format!(
            "The scale. It is {} pixels to 1 {unit}, but the file has no calibration stick to show \
             how that was found.",
            short(x)
        )
    })?;
    Ok(Scaled {
        stick: stick.clone(),
        unit: unit.to_owned(),
    })
}
