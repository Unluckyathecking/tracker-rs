//! What the tape measure saves and works out.

use crate::model::{Session, told};
use serde::{Deserialize, Serialize};
use tracker_core::geom::{Measured, Point};
use tracker_core::measure::{Place, Ruler};
use tracker_core::table::{Column, Value};

pub const KEY: &str = "tape";

/// More would hide the picture.
const MOST: usize = 50;

/// Shorter than this, in pixels, it is a slip.
const SHORTEST: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tape {
    /// Kept when another is deleted, as it may be written down somewhere.
    pub number: u32,
    pub from: Point,
    pub to: Point,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tapes {
    pub all: Vec<Tape>,
}

impl Tape {
    pub fn name(&self) -> String {
        format!("Tape {}", self.number)
    }
}

impl Tapes {
    pub fn of(session: &Session) -> Result<Self, String> {
        let tapes: Self = session.part(KEY)?;
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let inside = |p: Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
        let is_right = |(k, tape): (usize, &Tape)| {
            let before = k.checked_sub(1).map_or(0, |k| tapes.all[k].number);
            tape.number > before && inside(tape.from) && inside(tape.to)
        };
        if tapes.all.len() <= MOST && tapes.all.iter().enumerate().all(is_right) {
            Ok(tapes)
        } else {
            Err("The tapes in this project make no sense, so they are not shown.".into())
        }
    }

    fn save(&self, session: &mut Session, label: &'static str) -> Result<(), String> {
        session.set_part(KEY, label, self)
    }

    /// Put another tape on the picture. One without a length is passed over.
    pub fn add(session: &mut Session, from: Point, to: Point) -> Result<(), String> {
        let mut tapes = Self::of(session)?;
        let (from, to) = (on_picture(session, from), on_picture(session, to));
        if from.distance(to) < SHORTEST {
            return Ok(());
        }
        let last = tapes.all.last().map_or(0, |tape| tape.number);
        let number = last.checked_add(1).filter(|_| tapes.all.len() < MOST);
        let number = number.ok_or("There is no room for more tapes. Delete one first.")?;
        tapes.all.push(Tape { number, from, to });
        tapes.save(session, "tape measure")
    }

    pub fn delete(session: &mut Session, number: u32) -> Result<(), String> {
        let mut tapes = Self::of(session)?;
        tapes.all.retain(|tape| tape.number != number);
        tapes.save(session, "deleting a tape")
    }

    /// While an end is dragged. Call [`Session::settle`] after it.
    pub fn change(session: &mut Session, changed: Tape) -> Result<(), String> {
        let mut tapes = Self::of(session)?;
        for tape in &mut tapes.all {
            if tape.number == changed.number {
                tape.from = on_picture(session, changed.from);
                tape.to = on_picture(session, changed.to);
            }
        }
        session.adjust_part(KEY, "moving a tape", &tapes)
    }
}

/// A place at the very edge of the screen's picture can be a hair outside.
fn on_picture(session: &Session, at: Point) -> Point {
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h))
}

/// How long it is really, or why nobody can say.
pub fn length(session: &Session, tape: &Tape) -> Result<Measured, String> {
    let ruler = Ruler::new(session.project()).map_err(|why| why.to_string())?;
    let click = session.project().calibration.click_error();
    let (from, to) = (Place::click(tape.from, click), Place::click(tape.to, click));
    let found = ruler.tape(from, to).map_err(|why| why.to_string())?;
    Ok(found.length.measured())
}

pub fn unit(session: &Session) -> &str {
    session.project().calibration.unit()
}

/// The length as text, or why there is none.
pub fn reading(session: &Session, tape: &Tape) -> String {
    length(session, tape).map_or_else(|why| why, |length| told(length, unit(session)))
}

/// Or the doubt about every length would spoil the right ones.
pub const AS_FAR: &str = "A tape on something as far away as the line is right as it reads.";

/// What the uncertainty covers and what it does not.
pub fn about_uncertainty(session: &Session) -> &'static str {
    let calibration = &session.project().calibration;
    if calibration.has_rectangle() {
        "± allows for small errors in placing the ends and the corners of the rectangle. It does \
         not cover wrong sides typed for it, or something nearer to the camera or further away \
         than the rectangle."
    } else if calibration.scale.is_some() {
        "± allows for small errors in placing the ends and the scale. It does not cover a \
         wrong known length, or something nearer to the camera or further away."
    } else {
        "No scale is set, so tapes are in pixels. ± allows for small errors in placing the ends."
    }
}

/// The same length in every row, as a tape does not move.
pub fn columns(session: &Session) -> Vec<Column> {
    let rows = session.analysis().rows.len();
    let tapes = Tapes::of(session).unwrap_or_default();
    let as_far = match session.project().distance_doubt() {
        Some(_) => format!("{AS_FAR} "),
        None => String::new(),
    };
    let note = format!("Tape measure: {as_far}{}", about_uncertainty(session));
    let column = |tape: &Tape| {
        let length = length(session, tape).ok().and_then(Value::measured);
        let lengths = std::iter::repeat_n(length, rows);
        Column::numbers(&tape.name(), "", unit(session), lengths).with_note(&note)
    };
    tapes.all.iter().map(column).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::session;
    use tracker_core::analysis::Distance;

    fn tapes(session: &Session) -> Vec<Tape> {
        Tapes::of(session).unwrap().all
    }

    /// 100 pixels to the metre.
    fn scaled() -> Session {
        let mut session = session();
        session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        session.length_text = "2".into();
        session.set_length();
        session
    }

    #[test]
    fn a_tape_is_as_long_as_the_scale_says() {
        let mut session = scaled();
        Tapes::add(
            &mut session,
            Point::new(100.0, 100.0),
            Point::new(400.0, 500.0),
        )
        .unwrap();
        // The far end is held inside the picture, which is 480 high.
        let real = 300.0_f64.hypot(380.0) / 100.0;
        let length = length(&session, &tapes(&session)[0]).unwrap();
        assert!(
            (length.value - real).abs() < 1e-9 && length.sigma > 0.0,
            "{length:?}"
        );
        assert_eq!(unit(&session), "m");
    }

    /// One along the line itself is right, whatever every other length is.
    #[test]
    fn only_after_a_no_the_table_tells_which_tapes_are_right() {
        let mut session = scaled();
        let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        Tapes::add(&mut session, a, b).unwrap();
        let note = |session: &Session| columns(session)[0].note.clone();
        assert!(!note(&session).contains(AS_FAR));
        let (line, motion) = (2.5, 2.0);
        session
            .set_distance(Distance::Other { line, motion })
            .unwrap();
        assert!(note(&session).contains(AS_FAR));
        let length = length(&session, &tapes(&session)[0]).unwrap();
        assert!((length.value - 2.0).abs() < 1e-9);
    }

    #[test]
    fn without_a_scale_it_is_in_pixels_and_says_so() {
        let mut session = session();
        Tapes::add(&mut session, Point::new(0.0, 0.0), Point::new(30.0, 40.0)).unwrap();
        let length = length(&session, &tapes(&session)[0]).unwrap();
        assert!((length.value - 50.0).abs() < 1e-9 && length.sigma > 0.0);
        assert!(about_uncertainty(&session).starts_with("No scale is set"));
    }

    #[test]
    fn each_change_is_one_step_to_undo() {
        let mut session = session();
        let (a, b) = (Point::new(10.0, 10.0), Point::new(90.0, 10.0));
        Tapes::add(&mut session, a, b).unwrap();
        Tapes::add(&mut session, b, a).unwrap();
        let two = tapes(&session);
        for x in 1..5 {
            let moved = Tape {
                to: Point::new(f64::from(x), 50.0),
                ..two[0]
            };
            Tapes::change(&mut session, moved).unwrap();
        }
        session.settle();
        Tapes::delete(&mut session, 1).unwrap();
        assert_eq!(tapes(&session)[0].name(), "Tape 2");
        session.undo();
        assert_eq!(tapes(&session)[0].to, Point::new(4.0, 50.0));
        session.undo();
        assert_eq!(tapes(&session), two);
        session.undo();
        session.undo();
        assert!(tapes(&session).is_empty() && session.can_undo().is_none());
        for _ in 0..4 {
            session.redo();
        }
        assert_eq!(tapes(&session).len(), 1);
    }

    #[test]
    fn a_slip_makes_no_tape_and_there_is_a_most() {
        let mut session = session();
        let a = Point::new(10.0, 10.0);
        Tapes::add(&mut session, a, a).unwrap();
        assert!(tapes(&session).is_empty());
        for _ in 0..MOST {
            Tapes::add(&mut session, a, Point::new(50.0, 50.0)).unwrap();
        }
        let more = Tapes::add(&mut session, a, Point::new(50.0, 50.0));
        assert!(more.is_err() && tapes(&session).len() == MOST);
    }

    #[test]
    fn tapes_from_a_file_that_make_no_sense_are_refused_and_kept() {
        let on = Point::new(10.0, 10.0);
        let tape = |number, x| Tape {
            number,
            from: on,
            to: Point::new(x, 10.0),
        };
        for all in [
            vec![tape(1, 1e9)],
            vec![tape(1, -5.0)],
            vec![tape(0, 50.0)],
            vec![tape(2, 50.0), tape(2, 60.0)],
            (1..=60).map(|n| tape(n, 50.0)).collect(),
        ] {
            let mut session = session();
            session.set_part(KEY, "", &Tapes { all }).unwrap();
            let before = session.project().clone();
            assert!(Tapes::of(&session).is_err() && columns(&session).is_empty());
            assert!(Tapes::add(&mut session, on, Point::new(50.0, 50.0)).is_err());
            assert_eq!(session.project(), &before);
        }
    }

    #[test]
    fn a_tape_from_a_later_version_is_left_as_it_is() {
        #[derive(Default, PartialEq, Serialize, Deserialize)]
        struct Later {
            all: Vec<LaterTape>,
        }
        #[derive(PartialEq, Serialize, Deserialize)]
        struct LaterTape {
            number: u32,
            from: Point,
            to: Point,
            colour: String,
        }
        let (from, to) = (Point::new(10.0, 10.0), Point::new(50.0, 10.0));
        let tape = LaterTape {
            number: 1,
            from,
            to,
            colour: "red".into(),
        };
        let mut session = session();
        let later = Later { all: vec![tape] };
        session.set_part(KEY, "", &later).unwrap();
        let before = session.project().clone();
        assert!(Tapes::of(&session).is_err());
        assert!(Tapes::add(&mut session, from, to).is_err());
        assert!(Tapes::delete(&mut session, 1).is_err());
        assert_eq!(session.project(), &before);
    }
}
