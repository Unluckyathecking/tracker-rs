//! What the protractor saves and works out.

use crate::model::Session;
use crate::tools::angle::AngleUnit;
use crate::tools::ends::{self, End};
use crate::tools::kept::{All, Kept};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::measure::{MeasureError, Place, Reading, Ruler};
use tracker_core::table::Column;

/// An arm shorter than this, in pixels, is a slip.
const SHORTEST: f64 = 1.0;

/// The arc on the video shows it with an arrow instead.
pub const SIGN: &str = "In the table, anticlockwise is positive and clockwise is negative.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Angle {
    pub number: u32,
    pub corner: End,
    /// The end of the arm that the angle is counted from. Without one it is counted
    /// from straight down, as for a pendulum.
    #[serde(default)]
    pub from: Option<End>,
    pub to: End,
}

pub type Angles = All<Angle>;

impl Kept for Angle {
    const KEY: &'static str = "protractor";
    const WHAT: &'static str = "angle";
    const ADD: &'static str = "protractor";
    const MOVE: &'static str = "moving an angle";
    const DELETE: &'static str = "deleting an angle";

    fn number(&self) -> u32 {
        self.number
    }

    /// The corner, the arm that it is counted to, and the other if there is one.
    fn ends(&self) -> Vec<&End> {
        [&self.corner, &self.to]
            .into_iter()
            .chain(&self.from)
            .collect()
    }
}

impl Angle {
    pub fn name(&self) -> String {
        format!("Angle {}", self.number)
    }

    /// The same angle with these for its [`Kept::ends`].
    pub fn with_ends(&self, ends: impl IntoIterator<Item = End>) -> Self {
        let mut ends = ends.into_iter();
        let mut next = |old: &End| ends.next().unwrap_or(*old);
        Self {
            number: self.number,
            corner: next(&self.corner),
            to: next(&self.to),
            from: self.from.as_ref().map(next),
        }
    }
}

/// Put another angle on the picture. One without an arm is passed over.
pub fn add(session: &mut Session, corner: End, from: Option<End>, to: End) -> Result<(), String> {
    let is_short = |end: &End| end.at.distance(corner.at) < SHORTEST;
    if is_short(&to) || from.as_ref().is_some_and(is_short) {
        return Ok(());
    }
    Angles::add(session, |number| Angle {
        number,
        corner,
        from,
        to,
    })
}

/// `places` are where the [`Kept::ends`] of an angle are. Anticlockwise is positive.
fn read(ruler: &Ruler, places: &[Place]) -> Result<Reading, MeasureError> {
    let (corner, to) = (places[0], places[1]);
    if let Some(from) = places.get(2) {
        return ruler.protractor(corner, *from, to);
    }
    let arm = ruler
        .tape(corner, to)?
        .angle
        .ok_or(MeasureError::TooClose)?;
    // The arm is told from the x axis, a quarter turn on from straight down.
    let turn = arm.value + FRAC_PI_2;
    let value = if turn > PI { turn - TAU } else { turn };
    Ok(Reading { value, ..arm })
}

/// The angle, or why nobody can say.
pub fn measured(session: &Session, angle: &Angle) -> Result<Reading, String> {
    ends::measured(session, &angle.ends(), read)
}

/// Its size, whichever way it opens. The arrow on the video shows that.
pub fn size(reading: Reading) -> Reading {
    Reading {
        value: reading.value.abs(),
        ..reading
    }
}

/// Where an arm that hangs straight down from the corner would end, in the picture.
pub fn below(session: &Session, corner: Point, arm: Point) -> Option<Point> {
    let mapping = session.project().mapping().ok()?;
    let (top, end) = (mapping.to_world(corner), mapping.to_world(arm));
    let at = mapping.to_pixel(top - Point::new(0.0, top.distance(end)));
    at.is_finite().then_some(at)
}

/// What the uncertainty covers and what it does not.
pub fn about_uncertainty(session: &Session, angles: &[Angle]) -> String {
    let covers = match session.project().calibration.scale {
        Some(Scale::Rectangle { .. }) => {
            "It covers placing the corner, the arms and the rectangle that shows how the camera \
             was tilted."
        }
        _ => {
            "It covers placing the corner and the arms. It does not cover a camera that was not \
             square-on to them."
        }
    };
    let down = angles.iter().any(|angle| angle.from.is_none());
    let down = down.then_some("Straight down is along the axes, so it is as wrong as they are.");
    ["± gives a 95 % interval.", covers]
        .into_iter()
        .chain(down)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn columns(session: &Session) -> Vec<Column> {
    let angles = Angles::of(session).unwrap_or_default();
    let about = about_uncertainty(session, &angles.all);
    let note = format!("Protractor: {SIGN} {about}");
    let column = |angle: &Angle| {
        let found = ends::by_row(session, &angle.ends(), read);
        let column = AngleUnit::of(session).column(&angle.name(), &found);
        column.with_note(&note)
    };
    angles.all.iter().map(column).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{opened, session, tracked};
    use tracker_core::project::TrackedObject;

    const PIVOT: Point = Point::new(320.0, 240.0);

    /// Anticlockwise from straight down, seen in the picture, whose y goes down.
    fn hanging(angle: f64) -> Point {
        PIVOT + Point::new(angle.sin(), angle.cos()) * 200.0
    }

    fn fixed(session: &Session, at: Point) -> End {
        End::fixed(session, at)
    }

    fn all(session: &Session) -> Vec<Angle> {
        Angles::of(session).unwrap().all
    }

    #[test]
    fn an_arm_is_measured_from_straight_down() {
        let mut session = session();
        let real = 0.3_f64;
        let [pivot, arm, below] =
            [PIVOT, hanging(real), hanging(0.0)].map(|at| fixed(&session, at));
        add(&mut session, pivot, None, arm).unwrap();
        add(&mut session, pivot, Some(below), arm).unwrap();
        let half = |angle: Reading| 1.96 * angle.measured().sigma;
        let [down, line] = [0, 1].map(|k| measured(&session, &all(&session)[k]).unwrap());
        for angle in [down, line] {
            assert!((angle.value - real).abs() < 1e-9, "{angle:?}");
        }
        // Two clicks 200 pixels apart.
        let click = session.project().calibration.click_error();
        let stated = 1.96 * std::f64::consts::SQRT_2 * click / 200.0;
        assert!((half(down) - stated).abs() < 1e-5, "{}", half(down));
        // The line below was clicked too.
        assert!(half(line) > half(down));
        let about = about_uncertainty(&session, &all(&session));
        assert!(about.contains("square-on") && about.contains("along the axes"));
    }

    #[test]
    fn a_column_has_the_angle_in_every_row() {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        for frame in 0..3 {
            ball.marks.insert(frame, tracked(frame, 0, 1));
        }
        opened.project.objects.push(ball);
        let mut session = Session::new(opened);
        let (pivot, arm) = (fixed(&session, PIVOT), fixed(&session, hanging(-0.5)));
        add(&mut session, pivot, None, arm).unwrap();
        let columns = columns(&session);
        assert_eq!((columns.len(), columns[0].len()), (1, 3));
        assert_eq!(columns[0].heading(), "Angle 1 / °");
        let note = &columns[0].note;
        assert!(note.starts_with("Protractor: ") && note.contains("95 %") && note.contains(SIGN));
        for row in 0..3 {
            let angle = columns[0].value(row).unwrap();
            assert!((angle.value() + 0.5_f64.to_degrees()).abs() < 1e-9);
            assert!(angle.half().is_some_and(|half| half > 0.0));
        }
    }

    #[test]
    fn straight_down_turns_with_the_axes() {
        let mut session = session();
        let (pivot, arm) = (fixed(&session, PIVOT), fixed(&session, hanging(3.0)));
        add(&mut session, pivot, None, arm).unwrap();
        let value = |session: &Session| measured(session, &all(session)[0]).unwrap().value;
        assert!((value(&session) - 3.0).abs() < 1e-9);
        let below = |session: &Session| below(session, PIVOT, hanging(3.0)).unwrap();
        assert!(below(&session).distance(hanging(0.0)) < 1e-6);
        session.turn_axes(-0.5);
        // 3.5 is past half a turn.
        assert!((value(&session) - (3.5 - TAU)).abs() < 1e-9);
        assert!(below(&session).distance(hanging(-0.5)) < 1e-6);
    }

    #[test]
    fn the_order_of_the_arms_gives_the_sign_and_the_size_has_none() {
        let mut session = session();
        let [corner, right, up] = [(100.0, 300.0), (200.0, 300.0), (100.0, 200.0)]
            .map(|(x, y)| fixed(&session, Point::new(x, y)));
        add(&mut session, corner, Some(right), up).unwrap();
        add(&mut session, corner, Some(up), right).unwrap();
        let found = |k: usize| measured(&session, &all(&session)[k]).unwrap();
        assert!((found(0).value - FRAC_PI_2).abs() < 1e-12);
        assert!((found(1).value + FRAC_PI_2).abs() < 1e-12);
        assert_eq!(size(found(0)), size(found(1)));
        // A slip.
        add(&mut session, corner, Some(corner), up).unwrap();
        assert_eq!(all(&session).len(), 2);
    }

    #[test]
    fn an_angle_keeps_its_parts_in_order() {
        let session = session();
        let [a, b, c] = [1.0, 2.0, 3.0].map(|x| fixed(&session, Point::new(x, 0.0)));
        let angle = Angle {
            number: 4,
            corner: a,
            from: Some(c),
            to: b,
        };
        assert_eq!(angle.with_ends(angle.ends().into_iter().cloned()), angle);
        let short = Angle {
            from: None,
            ..angle
        };
        assert_eq!(short.ends(), [&a, &b]);
        assert_eq!(short.with_ends([c]).corner, c);
    }
}
