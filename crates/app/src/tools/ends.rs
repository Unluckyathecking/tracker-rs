//! The ends of a measuring tool. Each stays where it was put.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::geom::Point;
use tracker_core::measure::{MeasureError, Place, Ruler};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct End {
    /// Where it was put, in pixels.
    pub at: Point,
}

/// An end in a project. What a later version adds to it must not be dropped.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    x: f64,
    y: f64,
}

impl From<Saved> for End {
    fn from(Saved { x, y }: Saved) -> Self {
        let at = Point::new(x, y);
        Self { at }
    }
}

impl From<End> for Saved {
    fn from(End { at }: End) -> Self {
        Self { x: at.x, y: at.y }
    }
}

impl End {
    /// A place at the very edge of the screen's picture can be a hair outside.
    pub fn fixed(session: &Session, at: Point) -> Self {
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let at = Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h));
        Self { at }
    }

    pub fn is_inside(&self, session: &Session) -> bool {
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        (0.0..=w).contains(&self.at.x) && (0.0..=h).contains(&self.at.y)
    }
}

/// Take a reading for each row of [`Session::analysis`].
pub fn by_row<T: Clone>(
    session: &Session,
    ends: &[&End],
    read: impl Fn(&Ruler, &[Place]) -> Result<T, MeasureError>,
) -> Vec<Option<T>> {
    let rows = session.analysis().rows.len();
    vec![measured(session, ends, read).ok(); rows]
}

/// Take a reading, or say why there is none.
pub fn measured<T>(
    session: &Session,
    ends: &[&End],
    read: impl Fn(&Ruler, &[Place]) -> Result<T, MeasureError>,
) -> Result<T, String> {
    let click = session.project().calibration.click_error();
    let place = |end: &&End| Place::click(end.at, click);
    let places: Vec<Place> = ends.iter().map(place).collect();
    let ruler = Ruler::new(session.project()).map_err(|why| why.to_string())?;
    read(&ruler, &places).map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::session;

    #[test]
    fn an_end_is_held_inside_the_picture() {
        let session = session();
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let end = End::fixed(&session, Point::new(-3.0, 1e4));
        assert_eq!(end.at, Point::new(0.0, h));
        assert!(end.is_inside(&session));
        let outside = End {
            at: Point::new(w + 1.0, 0.0),
        };
        assert!(!outside.is_inside(&session));
    }

    #[test]
    fn an_end_is_saved_as_a_point_and_nothing_is_dropped_from_it() {
        let mut session = session();
        let old = vec![Point::new(1.5, 2.0)];
        session.set_part("old", "", &old).unwrap();
        let read: Vec<End> = session.part("old").unwrap();
        assert_eq!(read, [End::fixed(&session, old[0])]);
        session.set_part("new", "", &read).unwrap();
        assert_eq!(session.part::<Vec<Point>>("new").unwrap(), old);

        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        struct Later {
            x: f64,
            y: f64,
            colour: String,
        }
        let colour = "red".into();
        let later = vec![Later {
            x: 1.0,
            y: 2.0,
            colour,
        }];
        session.set_part("later", "", &later).unwrap();
        assert!(session.part::<Vec<End>>("later").is_err());
    }
}
