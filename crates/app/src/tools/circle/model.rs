//! What the circle saves and works out.

use super::scale;
use crate::model::{Listed, Session, Unit, told, told_up};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::ops::Range;
use tracker_core::analysis::Analysis;
use tracker_core::calibration::{CalibrationError, Mapping};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::measure::{Circle, MeasureError, Place, Ruler, is_in_view};
use tracker_core::notation::degrees;
use tracker_core::project::Project;

pub const KEY: &str = "circle";

/// More would hide the picture.
const MOST: usize = 50;

/// A click this near to the one before is the second of a double click, in pixels.
const SLIP: f64 = 3.0;

/// The fewest that a circle goes through.
pub const FEWEST: usize = 3;

/// Corners of the drawing. A large circle of which little shows has to look round too.
const CORNERS: usize = 720;

const BOUNCE: &str = "A bounce is marked in this part of the path, and the circle goes through both \
     sides of it. Choose a part on one side, unless the object stayed on the same circle.";

/// Which points the circle goes through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Through {
    #[default]
    Clicks,
    /// The object with this number, whichever is chosen.
    Object(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Points {
    pub through: Through,
    /// Those that were clicked, in pixels. They stay while an object's are used.
    pub clicks: Vec<Point>,
    /// The first and the last frame of the object's points, or all of them.
    pub part: Option<[usize; 2]>,
}

impl Points {
    pub fn of(session: &Session) -> Result<Self, String> {
        let points: Self = session.part(KEY)?;
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let is_inside = |p: &Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
        let last = session.clip.last();
        let is_right = points.clicks.len() <= MOST
            && points.clicks.iter().all(is_inside)
            && points.part.is_none_or(|[a, b]| a <= b && b <= last);
        if is_right {
            Ok(points)
        } else {
            Err("The circle in this project makes no sense, so it is not shown.".into())
        }
    }

    pub fn save(&self, session: &mut Session, label: &'static str) -> Result<(), String> {
        session.set_part(KEY, label, self)
    }

    /// Another point for the circle. The second click of a double one is passed over.
    pub fn add(session: &mut Session, at: Point) -> Result<(), String> {
        let mut points = Self::of(session)?;
        let at = on_picture(session, at);
        if points.clicks.last().is_some_and(|p| p.distance(at) < SLIP) {
            return Ok(());
        }
        if points.clicks.len() == MOST {
            return Err("There is no room for more points. Remove one first.".into());
        }
        points.clicks.push(at);
        points.save(session, "point on the circle")
    }

    pub fn remove_last(session: &mut Session) -> Result<(), String> {
        let mut points = Self::of(session)?;
        points.clicks.pop();
        points.save(session, "removing a point of the circle")
    }

    /// While a point is dragged. Call [`Session::settle`] after it.
    pub fn move_to(session: &mut Session, place: usize, to: Point) -> Result<(), String> {
        let mut points = Self::of(session)?;
        let to = on_picture(session, to);
        if let Some(point) = points.clicks.get_mut(place) {
            *point = to;
        }
        session.adjust_part(KEY, "moving a point of the circle", &points)
    }

    /// Whether there is anything to show, or to take away.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Use only what comes after this frame, or before it. The other end gives way if it has
    /// to.
    pub fn cut(&mut self, frame: usize, is_start: bool, last: usize) {
        let [from, to] = self.part.unwrap_or([0, last]);
        self.part = Some(match is_start {
            true => [frame, if to < frame { last } else { to }],
            false => [if from > frame { 0 } else { from }, frame],
        });
    }

    fn rows(&self, analysis: &Analysis) -> Range<usize> {
        let rows = &analysis.rows;
        match self.part {
            None => 0..rows.len(),
            Some([from, to]) => {
                let before = |end: usize| rows.partition_point(|row| row.frame < end);
                before(from)..before(to.saturating_add(1))
            }
        }
    }

    /// Whether an object's path is used, and not clicks.
    pub fn is_path(&self) -> bool {
        self.through != Through::Clicks
    }

    /// The object whose path is used, with its motion if it has any points. For clicks, that
    /// is the chosen one.
    pub fn object<'a>(&self, session: &'a Session) -> Option<(&'a Listed, Option<&'a Analysis>)> {
        let chosen = session.chosen_object();
        match self.through {
            Through::Object(number) if number != chosen.number => {
                let object = session.objects().iter().find(|o| o.number == number)?;
                let mut others = session.other_analyses();
                let other = others.find(|(other, _)| other.number == number);
                Some((object, other.map(|(_, analysis)| analysis)))
            }
            _ => Some((chosen, Some(session.analysis()))),
        }
    }

    /// The best circle in a project, which need not be the one that is open. `analysis` is
    /// that of the object.
    pub fn fit(&self, project: &Project, analysis: &Analysis) -> Result<Circle, MeasureError> {
        if self.is_path() {
            return analysis.circle(self.rows(analysis));
        }
        let error = project.calibration.click_error();
        let places: Vec<Place> = self
            .clicks
            .iter()
            .map(|at| Place::click(*at, error))
            .collect();
        let mut found = Ruler::new(project)?.circle(&places)?;
        let has_marks = project.objects.iter().any(|o| !o.marks.is_empty());
        if project.calibration.origin.is_none() && has_marks {
            // The mark that is zero was clicked too, and the centre counts from it.
            let (mapping, zero) = (project.mapping()?, project.zero().place);
            let zero = mapping.covariance(zero, Cov2::round(error));
            found.centre_cov = found.centre_cov + zero;
        }
        Ok(found)
    }
}

/// A place at the very edge of the screen's picture can be a hair outside.
fn on_picture(session: &Session, at: Point) -> Point {
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h))
}

/// A circle, and where it is in the picture.
#[derive(Clone, Debug)]
pub struct Found {
    pub circle: Circle,
    /// In pixels, if the camera could see it.
    pub centre: Result<Point, String>,
    /// The parts of it that show, in pixels. With a tilted camera it looks like an ellipse.
    pub outline: Vec<Vec<Point>>,
    pub mapping: Mapping,
    /// Such as `38 points, from 0.10 s to 0.45 s`, for an object.
    pub stretch: Option<String>,
    /// What it goes through, in pixels.
    pub through: Vec<Point>,
    /// Whether a rectangle that took its sides from this circle would still be right about
    /// how sure lengths are.
    pub is_covered: bool,
    /// How many of these points the user still has to look at.
    pub to_check: usize,
    /// Whether the path has a marked bounce in it.
    pub has_bounce: bool,
}

/// Work out the circle, or say why there is none.
pub fn look(session: &Session, points: &Points) -> Result<Found, String> {
    let project = session.project();
    let gone = "The object of this circle has been removed. Choose above what it goes through.";
    let (object, analysis) = points.object(session).ok_or(gone)?;
    let none = "The object of this circle has no points now.";
    let analysis = analysis.ok_or(none)?;
    let circle = points.fit(project, analysis);
    let circle = circle.map_err(|why| why_none(&why, points))?;
    let mapping = project.mapping().map_err(|why| why.to_string())?;
    let (mut stretch, mut to_check, mut has_bounce) = (None, 0, false);
    let mut through = points.clicks.clone();
    if points.is_path() {
        let rows = &analysis.rows[points.rows(analysis)];
        let marks = &project.objects[object.place].marks;
        let pixels = rows.iter().filter_map(|row| marks.get(&row.frame));
        through = pixels.map(|mark| mark.pixel).collect();
        let count = rows.len();
        has_bounce = rows.windows(2).any(|w| w[0].part != w[1].part);
        if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
            let (from, to) = (session.clock(first.frame), session.clock(last.frame));
            stretch = Some(format!("{count} points, from {from} to {to}"));
        }
        let unsure = project.to_check(object.place);
        let is_unsure = |frame: usize| unsure.binary_search(&frame).is_ok();
        to_check = rows.iter().filter(|row| is_unsure(row.frame)).count();
    }
    let place = seen(&mapping, circle.centre);
    let centre = place.ok_or("The camera could not see this centre, so nothing can count from it.");
    Ok(Found {
        centre: centre.map_err(Into::into),
        outline: outline(session, &mapping, &circle),
        mapping,
        circle,
        is_covered: scale::is_covered(project, &circle, &through),
        through,
        stretch,
        to_check,
        has_bounce,
    })
}

/// Where in the picture a place on the plane is. Past the horizon of a tilted plane, and
/// further out than a lens can show, there are still numbers, but of nowhere.
pub fn seen(mapping: &Mapping, place: Point) -> Option<Point> {
    let at = mapping.to_pixel(place);
    let is_seen = at.is_finite()
        && is_in_view(mapping, at)
        && mapping.to_world(at).distance(place) < 1e-6 * (1.0 + place.length());
    is_seen.then_some(at)
}

fn outline(session: &Session, mapping: &Mapping, circle: &Circle) -> Vec<Vec<Point>> {
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    // So far outside that it still reaches the sides of the picture.
    let shows =
        |p: &Point| (-0.2 * w..=1.2 * w).contains(&p.x) && (-0.2 * h..=1.2 * h).contains(&p.y);
    let mut parts = vec![Vec::new()];
    for k in 0..=CORNERS {
        let turn = TAU * k as f64 / CORNERS as f64;
        let place = circle.centre + Point::new(circle.radius.value, 0.0).rotated(turn);
        match (seen(mapping, place).filter(shows), parts.last_mut()) {
            (Some(at), Some(part)) => part.push(at),
            (None, Some(part)) if !part.is_empty() => parts.push(Vec::new()),
            _ => {}
        }
    }
    parts.retain(|part| part.len() > 1);
    parts
}

fn why_none(why: &MeasureError, points: &Points) -> String {
    let is_object = points.is_path();
    match why {
        MeasureError::TooFewPoints if is_object => {
            "A circle needs at least 3 points, and this part has fewer.".into()
        }
        MeasureError::TooFewPoints => {
            let n = points.clicks.len();
            format!("Click at least {FEWEST} points round the circle. {n} so far.")
        }
        MeasureError::TooStraight if is_object => {
            "This path covers too short an arc to know the radius. Use a part where the object \
             goes further round."
                .into()
        }
        MeasureError::TooStraight => {
            "These points cover too short an arc to know the radius. Click some further round."
                .into()
        }
        MeasureError::TooCrowded if is_object => {
            "The object hardly moved here, so its points are too close together to know the \
             radius."
                .into()
        }
        MeasureError::OutOfReach => {
            "Some of these points are outside the area that can be measured.".into()
        }
        MeasureError::Scale(CalibrationError::ZeroUnseen) => why.to_string(),
        _ => why.to_string(),
    }
}

/// To three figures, for a number whose uncertainty is not known.
pub fn rough(value: f64) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let digits = 2 - value.abs().log10().floor() as i32;
    let step = 10f64.powi(digits.abs());
    match digits >= 0 {
        true => (value * step).round() / step,
        false => (value / step).round() * step,
    }
}

impl Found {
    /// Such as `25.1 ± 0.3 cm`. Points that are not on a circle give no uncertainty.
    pub fn radius(&self, unit: &str) -> String {
        match self.circle.is_off {
            true => format!("about {}", told(exact(self.circle.radius.value), unit)),
            false => told(self.circle.radius.measured(), unit),
        }
    }

    pub fn centre(&self, unit: &str) -> [String; 2] {
        let (at, cov) = (self.circle.centre, self.circle.centre_cov);
        [(at.x, cov.sigma_x()), (at.y, cov.sigma_y())].map(|(value, sigma)| {
            match self.circle.is_off {
                true => format!("about {}", told(exact(value), unit)),
                false => told(Measured::new(value, sigma), unit),
            }
        })
    }

    /// What to know before trusting it, the most serious first, and whether it is a warning.
    pub fn remarks(&self, session: &Session) -> Vec<(String, bool)> {
        let unit = session.project().calibration.unit();
        let mut remarks = Vec::new();
        if self.has_bounce {
            remarks.push((BOUNCE.to_owned(), true));
        }
        // Nobody can click so well that less than this would mean anything.
        let least = 0.1 * self.circle.radius.placing;
        let stray = |spread: f64| match spread < least {
            true => format!("less than {}", told_up(rough(least), unit)),
            false => told_up(rough(spread), unit),
        };
        let round = self.circle.reach.to_degrees().round();
        match self.circle.spread {
            Some(spread) if self.circle.is_off => {
                let tilt = match session.project().calibration.has_rectangle() {
                    true => "",
                    false => {
                        " If the real path is round, the camera looked at it from the side, \
                         which “Camera correction” can put right."
                    }
                };
                remarks.push((
                    format!(
                        "These points are not on a circle. They are typically {} off the best \
                         one, so nothing can be said of how sure it is.{tilt}",
                        stray(spread)
                    ),
                    true,
                ));
            }
            Some(spread) => remarks.push((
                format!(
                    "The points go {} round it, and are typically {} off it.",
                    degrees(round, 0),
                    stray(spread)
                ),
                false,
            )),
            None => remarks.push((
                format!(
                    "The points go {} round it. Any 3 points are on some circle, so \
                     click more to see whether this one is right.",
                    degrees(round, 0)
                ),
                false,
            )),
        }
        if self.to_check > 0 {
            let n = self.to_check;
            let these = if n == 1 {
                "One of these points still has"
            } else {
                "Some of these points still have"
            };
            remarks.push((format!("{these} to be checked."), true));
        }
        remarks
    }
}

fn exact(value: f64) -> Measured {
    Measured::new(rough(value), 0.0)
}

/// What the centre is counted from.
pub fn counts_from(session: &Session) -> &'static str {
    let project = session.project();
    if project.calibration.origin.is_some() {
        "the zero of the axes"
    } else if project.objects.iter().any(|o| !o.marks.is_empty()) {
        "the first point"
    } else {
        "the bottom left corner of the picture"
    }
}

/// What the uncertainty covers and what it does not.
pub fn about_uncertainty(session: &Session) -> String {
    let calibration = &session.project().calibration;
    let scale = if calibration.has_rectangle() {
        "± allows for small errors in placing the points and the corners of the rectangle. It \
         does not cover wrong sides typed for it, or a circle that is not flat against it."
    } else if calibration.scale.is_some() {
        "± allows for small errors in placing the points and the scale. It does not cover a \
         wrong known length, a circle nearer to the camera or further away, or a camera that \
         was not square-on."
    } else {
        "No scale is set, so the circle is in pixels. ± allows for small errors in placing the \
         points, but not for a camera that was not square-on."
    };
    scale.into()
}

/// Whether the axes count from this centre already.
pub fn is_zero(session: &Session, centre: Point) -> bool {
    let origin = session.project().calibration.origin;
    origin.is_some_and(|zero| zero.distance(centre) < 1e-3)
}

/// Said before the zero is moved.
pub fn about_zero(session: &Session) -> String {
    let before = match session.project().calibration.origin {
        Some(_) => "It takes the place of the zero that you set.",
        None => "Positions no longer count from the first point then.",
    };
    format!(
        "{before} The axes keep their direction. No ± of a position will allow for how sure the centre is."
    )
}

/// Make the centre the zero of the axes.
pub fn set_zero(session: &mut Session, found: &Found) -> Result<(), String> {
    session.place_zero(found.centre.clone()?)
}

/// Make the radius this long, in this unit.
pub fn set_radius(
    session: &mut Session,
    points: &Points,
    found: &Found,
    (typed, unit): (f64, Unit),
) -> Result<(), String> {
    let plan = scale::plan(session, found, (typed, unit))?;
    plan.check(session, points, typed)?;
    session.set_scale(plan.scale, unit)
}

#[cfg(test)]
mod tests;
