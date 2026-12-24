//! The ends of a measuring tool. Each stays where it was put, or sticks to a tracked
//! object and goes along with it.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tracker_core::geom::Point;
use tracker_core::measure::{self, MeasureError, Place, Ruler};
use tracker_core::project::{Mark, TrackedObject};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct End {
    /// Where it was put, in pixels. It goes back there if it has to let go.
    pub at: Point,
    /// The name of the object that it sticks to.
    pub on: Option<String>,
}

/// An end in a project. It is a point with something added.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    x: f64,
    y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on: Option<String>,
}

impl From<Saved> for End {
    fn from(Saved { x, y, on }: Saved) -> Self {
        let at = Point::new(x, y);
        Self { at, on }
    }
}

impl From<End> for Saved {
    fn from(End { at, on }: End) -> Self {
        Self {
            x: at.x,
            y: at.y,
            on,
        }
    }
}

impl End {
    /// One that stays. A place at the very edge of the screen's picture can be a hair
    /// outside.
    pub fn fixed(session: &Session, at: Point) -> Self {
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let at = Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h));
        Self { at, on: None }
    }

    pub fn is_inside(&self, session: &Session) -> bool {
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        (0.0..=w).contains(&self.at.x) && (0.0..=h).contains(&self.at.y)
    }

    /// Where it is in a frame, or a sentence on why nobody can say.
    pub fn place(&self, session: &Session, frame: usize) -> Result<Place, String> {
        let Some(name) = &self.on else {
            return Ok(Place::click(self.at));
        };
        let mark = used_mark(called(session, name)?, frame);
        mark.map(place_of).ok_or_else(|| {
            format!("\"{name}\" has no point in use in this frame, so there is no reading.")
        })
    }

    /// Where it is in every frame, if it sticks to something.
    fn track(&self, session: &Session) -> Result<Option<BTreeMap<usize, Place>>, String> {
        let Some(name) = &self.on else {
            return Ok(None);
        };
        let object = called(session, name)?;
        let used = |frame: &usize| Some((*frame, place_of(used_mark(object, *frame)?)));
        Ok(Some(object.marks.keys().filter_map(used).collect()))
    }

    /// It stays where it is in this frame from now on.
    pub fn let_go(&self, session: &Session, frame: usize) -> Self {
        let place = self.place(session, frame);
        Self::fixed(session, place.map_or(self.at, |place| place.pixel))
    }
}

/// The object that an end sticks to. An object has nothing else to be known by, and
/// its place in the list may come to be another's.
fn called<'a>(session: &'a Session, name: &str) -> Result<&'a TrackedObject, String> {
    let mut objects = session.project().objects.iter().filter(|o| o.name == name);
    match (objects.next(), objects.next()) {
        (Some(object), None) => Ok(object),
        (None, _) => Err(format!(
            "No object is called \"{name}\" any more, so there is no reading."
        )),
        _ => Err(format!(
            "More than one object is called \"{name}\", so there is no reading."
        )),
    }
}

fn used_mark(object: &TrackedObject, frame: usize) -> Option<&Mark> {
    let is_used = !object.left_out.contains(&frame);
    object.marks.get(&frame).filter(|_| is_used)
}

fn place_of(mark: &Mark) -> Place {
    match mark.run {
        Some(_) => Place::tracked(mark.pixel, mark.cov),
        // Its uncertainty is already that of a click.
        None => Place {
            pixel: mark.pixel,
            cov: mark.cov,
        },
    }
}

/// The object whose middle is here in this frame, and where that is. `reach` is how
/// far a hand can miss it by, in pixels.
pub fn under(session: &Session, frame: usize, at: Point, reach: f64) -> Option<(String, Point)> {
    let near = |object: &TrackedObject| {
        let mark = used_mark(object, frame)?;
        let away = mark.pixel.distance(at);
        // Its edge must stay free, for measuring how large it is.
        let is_near = away <= reach.max(0.5 * mark.radius);
        let is_known = called(session, &object.name).is_ok();
        (is_near && is_known).then(|| (away, object.name.clone(), mark.pixel))
    };
    let objects = session.project().objects.iter().filter_map(near);
    let nearest = objects.min_by(|a, b| a.0.total_cmp(&b.0));
    nearest.map(|(_, name, at)| (name, at))
}

pub fn sticks(end: &End, name: &str) -> bool {
    end.on.as_deref() == Some(name)
}

/// Ends for a new tool, each put down in a frame. Those on an object stick to it. If
/// there would be two on the same one, somebody is measuring the object itself or how
/// far it went, so neither does.
pub fn put(session: &Session, places: &[(usize, Point)], reach: f64) -> Vec<End> {
    let on = |&(frame, at): &(usize, Point)| under(session, frame, at, reach).map(|(name, _)| name);
    let names: Vec<Option<String>> = places.iter().map(on).collect();
    let is_alone = |name: &String| names.iter().flatten().filter(|n| *n == name).count() == 1;
    let ends = places.iter().zip(&names);
    ends.map(|(&(_, at), name)| End {
        on: name.clone().filter(&is_alone),
        ..End::fixed(session, at)
    })
    .collect()
}

/// What an end goes along with, as a sentence.
pub fn about<'a>(ends: impl IntoIterator<Item = &'a End>) -> Option<String> {
    let names: Vec<String> = ends
        .into_iter()
        .filter_map(|end| Some(format!("\"{}\"", end.on.as_ref()?)))
        .collect();
    (!names.is_empty()).then(|| format!("It goes along with {}.", names.join(" and ")))
}

/// Take a reading for each row of [`Session::analysis`]. There is none where an end is
/// on an object that has no point.
pub fn by_row<T: Clone>(
    session: &Session,
    ends: &[&End],
    read: impl Fn(&Ruler, &[Place]) -> Result<T, MeasureError>,
) -> Vec<Option<T>> {
    let rows = &session.analysis().rows;
    let tracks: Result<Vec<_>, String> = ends.iter().map(|end| end.track(session)).collect();
    let (Ok(ruler), Ok(tracks)) = (Ruler::new(session.project()), tracks) else {
        return vec![None; rows.len()];
    };
    if tracks.iter().all(Option::is_none) {
        let places: Vec<Place> = ends.iter().map(|end| Place::click(end.at)).collect();
        return vec![read(&ruler, &places).ok(); rows.len()];
    }
    let ends: Vec<measure::End<'_>> = ends
        .iter()
        .zip(&tracks)
        .map(|(end, track)| match track {
            Some(track) => measure::End::Moving(track),
            None => measure::End::Fixed(Place::click(end.at)),
        })
        .collect();
    let frames = rows.iter().map(|row| row.frame);
    let read = measure::by_frame(&ends, frames, |places| read(&ruler, places));
    read.into_iter().map(|(_, reading)| reading.ok()).collect()
}

/// Take a reading in one frame, or say why there is none.
pub fn in_frame<T>(
    session: &Session,
    frame: usize,
    ends: &[&End],
    read: impl Fn(&Ruler, &[Place]) -> Result<T, MeasureError>,
) -> Result<T, String> {
    let places: Result<Vec<Place>, String> =
        ends.iter().map(|end| end.place(session, frame)).collect();
    let ruler = Ruler::new(session.project()).map_err(|why| why.to_string())?;
    read(&ruler, &places?).map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{opened, place, tracked};
    use tracker_core::calibration::CLICK_SIGMA;

    /// "Ball" is followed from frame 0 to 4. "Cap" is put by hand in frame 2 alone.
    fn session() -> Session {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        for frame in 0..5 {
            ball.marks.insert(frame, tracked(frame, 0, 1));
        }
        let mut cap = TrackedObject::new("Cap");
        cap.marks
            .insert(2, Mark::by_hand(0.03, Point::new(400.0, 50.0), 12.0));
        opened.project.objects = vec![ball, cap];
        Session::new(opened)
    }

    fn on(name: &str) -> End {
        End {
            at: Point::new(10.0, 10.0),
            on: Some(name.into()),
        }
    }

    #[test]
    fn an_end_goes_along_with_its_object() {
        let session = session();
        for frame in 0..5 {
            let found = on("Ball").place(&session, frame).unwrap();
            assert_eq!(found.pixel, place(frame));
        }
        let why = on("Ball").place(&session, 5).unwrap_err();
        assert!(why.contains("no point in use"), "{why}");
        let why = on("Bat").place(&session, 0).unwrap_err();
        assert!(why.contains("any more"), "{why}");
    }

    /// The click counts once, whether it began a track or is the point itself.
    #[test]
    fn the_click_is_in_the_uncertainty_once() {
        let session = session();
        let sigma = |name: &str, frame| on(name).place(&session, frame).unwrap().cov.sigma_x();
        assert!((sigma("Ball", 0) - CLICK_SIGMA).abs() < 1e-12);
        assert!((sigma("Ball", 3) - CLICK_SIGMA.hypot(0.02)).abs() < 1e-12);
        assert!((sigma("Cap", 2) - CLICK_SIGMA).abs() < 1e-12);
    }

    #[test]
    fn a_point_that_is_left_out_gives_no_reading() {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        for frame in 0..5 {
            ball.marks.insert(frame, tracked(frame, 0, 1));
        }
        ball.left_out.insert(2);
        // Its rows are those of the first object, which has every point.
        let mut other = ball.clone();
        other.left_out.clear();
        other.name = "Other".into();
        opened.project.objects = vec![other, ball];
        let session = Session::new(opened);
        let fixed = End::fixed(&session, Point::new(0.0, 0.0));
        let read = by_row(&session, &[&fixed, &on("Ball")], |ruler, p| {
            ruler.tape(p[0], p[1])
        });
        let has: Vec<bool> = read.iter().map(Option::is_some).collect();
        assert_eq!(has, [true, true, false, true, true]);
        assert!(under(&session, 2, place(2), 1.0).is_some_and(|(name, _)| name == "Other"));
    }

    #[test]
    fn only_the_middle_of_an_object_is_sticky() {
        let session = session();
        let near = |x: f64, reach| under(&session, 1, place(1) + Point::new(x, 0.0), reach);
        assert_eq!(near(0.0, 1.0), Some(("Ball".into(), place(1))));
        assert!(near(5.9, 1.0).is_some() && near(6.1, 1.0).is_none());
        // On a small screen a hand is less exact.
        assert!(near(9.0, 10.0).is_some());
        assert!(under(&session, 7, place(1), 10.0).is_none());
    }

    #[test]
    fn across_an_object_and_between_two_of_its_places_nothing_sticks() {
        let session = session();
        let away = Point::new(20.0, 20.0);
        let names = |places: &[(usize, Point)]| -> Vec<Option<String>> {
            let ends = put(&session, places, 3.0);
            ends.into_iter().map(|end| end.on).collect()
        };
        assert_eq!(
            names(&[(0, place(0)), (0, away)]),
            [Some("Ball".into()), None]
        );
        assert_eq!(names(&[(0, place(0)), (4, place(4))]), [None, None]);
        let three = [(2, place(2)), (2, Point::new(400.0, 50.0)), (2, away)];
        assert_eq!(
            names(&three),
            [Some("Ball".into()), Some("Cap".into()), None]
        );
    }

    #[test]
    fn two_objects_of_one_name_are_not_mixed_up() {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        ball.marks.insert(0, tracked(0, 0, 1));
        opened.project.objects = vec![ball.clone(), ball];
        let session = Session::new(opened);
        assert!(under(&session, 0, place(0), 5.0).is_none());
        let why = on("Ball").place(&session, 0).unwrap_err();
        assert!(why.starts_with("More than one"), "{why}");
        // It can still be let go of, and stays where it was put.
        assert_eq!(on("Ball").let_go(&session, 0).at, Point::new(10.0, 10.0));
    }

    #[test]
    fn a_place_saved_before_ends_could_stick_is_read() {
        let mut session = session();
        let old = vec![Point::new(1.5, 2.0)];
        session.set_part("old", "", &old).unwrap();
        let read: Vec<End> = session.part("old").unwrap();
        assert_eq!(read, [End::fixed(&session, old[0])]);
        let new = vec![on("Ball"), read[0].clone()];
        session.set_part("new", "", &new).unwrap();
        assert_eq!(session.part::<Vec<End>>("new").unwrap(), new);
    }
}
