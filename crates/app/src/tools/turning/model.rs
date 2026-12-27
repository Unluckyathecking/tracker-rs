//! What the turning tool saves.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::geom::{Measured, Point};

pub const KEY: &str = "turning";

/// The point that the object turns about.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum About {
    Origin,
    /// In pixels of the video.
    Place {
        at: Point,
    },
    /// The number of an object, which stays its own when others are removed.
    Object {
        number: u32,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[default]
    Degrees,
    Radians,
}

impl Unit {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Degrees => "°",
            Self::Radians => "rad",
        }
    }

    /// From radians.
    pub fn of(self, angle: Measured) -> Measured {
        match self {
            Self::Degrees => Measured::new(angle.value.to_degrees(), angle.sigma.to_degrees()),
            Self::Radians => angle,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Nothing is worked out until it is chosen.
    pub about: Option<About>,
    pub unit: Unit,
}

impl Settings {
    pub fn of(session: &Session) -> Result<Self, String> {
        let settings: Self = session.part(KEY)?;
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let is_right = match settings.about {
            Some(About::Place { at }) => (0.0..=w).contains(&at.x) && (0.0..=h).contains(&at.y),
            _ => true,
        };
        if is_right {
            Ok(settings)
        } else {
            Err("The point to turn about in this project is not on the video, so no angles are shown.".into())
        }
    }

    pub fn set_about(session: &mut Session, about: Option<About>) -> Result<(), String> {
        let mut settings = Self::of(session)?;
        settings.about = about.map(|about| on_picture(session, about));
        session.set_part(KEY, "point to turn about", &settings)
    }

    /// While it is dragged. Call [`Session::settle`] after it.
    pub fn move_to(session: &mut Session, at: Point) -> Result<(), String> {
        let mut settings = Self::of(session)?;
        settings.about = Some(on_picture(session, About::Place { at }));
        session.adjust_part(KEY, "moving the point to turn about", &settings)
    }

    pub fn set_unit(session: &mut Session, unit: Unit) -> Result<(), String> {
        let settings = Self::of(session)?;
        session.set_part(KEY, "unit of angles", &Self { unit, ..settings })
    }
}

/// A place at the very edge of the screen's picture can be a hair outside.
fn on_picture(session: &Session, about: About) -> About {
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    match about {
        About::Place { at } => About::Place {
            at: Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h)),
        },
        other => other,
    }
}

/// The point in a frame, in pixels, if it is known there.
pub fn centre_in(session: &Session, about: About, frame: usize) -> Option<Point> {
    match about {
        About::Origin => Some(session.project().zero().place),
        About::Place { at } => Some(at),
        About::Object { number } => {
            let object = session.objects().iter().find(|o| o.number == number)?;
            mark(session, object.place, frame)
        }
    }
}

pub fn mark(session: &Session, place: usize, frame: usize) -> Option<Point> {
    let object = session.project().objects.get(place)?;
    object.marks.get(&frame).map(|mark| mark.pixel)
}
