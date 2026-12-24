//! What the tape measure saves and works out.

use crate::model::{Session, told};
use crate::tools::angle::AngleUnit;
use crate::tools::ends::{self, End};
use crate::tools::kept::{All, Kept};
use serde::{Deserialize, Serialize};
use tracker_core::measure::{self, MeasureError, Place, Ruler};
use tracker_core::table::{Column, Value};

/// Shorter than this, in pixels, it is a slip.
const SHORTEST: f64 = 1.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tape {
    pub number: u32,
    pub from: End,
    pub to: End,
}

pub type Tapes = All<Tape>;

impl Kept for Tape {
    const KEY: &'static str = "tape";
    const WHAT: &'static str = "tape";
    const ADD: &'static str = "tape measure";
    const MOVE: &'static str = "moving a tape";
    const DELETE: &'static str = "deleting a tape";

    fn number(&self) -> u32 {
        self.number
    }

    fn ends(&self) -> Vec<&End> {
        vec![&self.from, &self.to]
    }
}

impl Tape {
    pub fn name(&self) -> String {
        format!("Tape {}", self.number)
    }

    /// The name of the column with its direction.
    fn direction(&self) -> String {
        format!("{}, direction", self.name())
    }

    pub fn moves(&self) -> bool {
        self.ends().iter().any(|end| end.on.is_some())
    }
}

/// Put another tape on the picture. One without a length is passed over.
pub fn add(session: &mut Session, from: End, to: End) -> Result<(), String> {
    if from.at.distance(to.at) < SHORTEST {
        return Ok(());
    }
    Tapes::add(session, |number| Tape { number, from, to })
}

fn read(ruler: &Ruler, places: &[Place]) -> Result<measure::Tape, MeasureError> {
    ruler.tape(places[0], places[1])
}

/// How long it is really in a frame, and its direction, or why nobody can say.
pub fn measured(session: &Session, tape: &Tape, frame: usize) -> Result<measure::Tape, String> {
    ends::in_frame(session, frame, &tape.ends(), read)
}

pub fn unit(session: &Session) -> &str {
    session.project().calibration.unit()
}

/// The length and direction as text, or why there are none.
pub fn reading(session: &Session, tape: &Tape, frame: usize) -> String {
    let found = match measured(session, tape, frame) {
        Ok(found) => found,
        Err(why) => return why,
    };
    let length = told(found.length.measured(), unit(session));
    match found.angle {
        Some(angle) => {
            let angle = AngleUnit::of(session).told(angle.measured());
            format!("{length}, {angle}")
        }
        None => length,
    }
}

/// What the uncertainty covers and what it does not.
pub fn about_uncertainty(session: &Session) -> &'static str {
    if session.project().calibration.scale.is_some() {
        "± gives a 95 % interval. It covers placing the ends and the scale. It does not \
         cover a wrong known length, a camera that was not square-on, or something nearer to \
         the camera or further away."
    } else {
        "No scale is set, so tapes are in pixels. ± gives a 95 % interval for placing the ends."
    }
}

/// Its length, and its direction too if that can change.
fn columns_of(session: &Session, tape: &Tape) -> Vec<Column> {
    let found = ends::by_row(session, &tape.ends(), read);
    let length = |tape: &Option<measure::Tape>| Value::measured(tape.as_ref()?.length.measured());
    let mut columns = vec![Column::numbers(
        &tape.name(),
        "",
        unit(session),
        found.iter().map(length),
    )];
    if tape.moves() {
        let angles: Vec<_> = found.iter().map(|tape| tape.as_ref()?.angle).collect();
        columns.push(AngleUnit::of(session).column(&tape.direction(), &angles));
    }
    columns
}

pub fn columns(session: &Session) -> Vec<Column> {
    let tapes = Tapes::of(session).unwrap_or_default();
    let columns = tapes.all.iter().flat_map(|tape| columns_of(session, tape));
    columns.collect()
}

/// Whether the direction of a tape goes round and round.
pub fn has_turned(session: &Session) -> bool {
    let tapes = Tapes::of(session).unwrap_or_default();
    let is_direction = |c: &&Column| tapes.all.iter().any(|tape| tape.direction() == c.name);
    let mut directions = session.tool_columns().iter().filter(is_direction);
    directions.any(|column| AngleUnit::of(session).has_turned(column))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{opened, place, session, tracked};
    use crate::tools::ends::Held;
    use crate::tools::kept::MOST;
    use tracker_core::geom::{Measured, Point};
    use tracker_core::project::TrackedObject;

    fn tapes(session: &Session) -> Vec<Tape> {
        Tapes::of(session).unwrap().all
    }

    fn add(session: &mut Session, from: Point, to: Point) -> Result<(), String> {
        let ends = [from, to].map(|at| End::fixed(session, at));
        let [from, to] = ends;
        super::add(session, from, to)
    }

    fn length(session: &Session, tape: &Tape) -> Measured {
        measured(session, tape, 0).unwrap().length.measured()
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
        add(
            &mut session,
            Point::new(100.0, 100.0),
            Point::new(400.0, 500.0),
        )
        .unwrap();
        // The far end is held inside the picture, which is 480 high.
        let real = 300.0_f64.hypot(380.0) / 100.0;
        let length = length(&session, &tapes(&session)[0]);
        assert!(
            (length.value - real).abs() < 1e-9 && length.sigma > 0.0,
            "{length:?}"
        );
        assert_eq!(unit(&session), "m");
    }

    #[test]
    fn without_a_scale_it_is_in_pixels_and_says_so() {
        let mut session = session();
        add(&mut session, Point::new(0.0, 0.0), Point::new(30.0, 40.0)).unwrap();
        let length = length(&session, &tapes(&session)[0]);
        assert!((length.value - 50.0).abs() < 1e-9 && length.sigma > 0.0);
        assert!(about_uncertainty(&session).starts_with("No scale is set"));
    }

    #[test]
    fn each_change_is_one_step_to_undo() {
        let mut session = session();
        let (a, b) = (Point::new(10.0, 10.0), Point::new(90.0, 10.0));
        add(&mut session, a, b).unwrap();
        add(&mut session, b, a).unwrap();
        let two = tapes(&session);
        for x in 1..5 {
            let moved = Tape {
                to: End::fixed(&session, Point::new(f64::from(x), 50.0)),
                ..two[0].clone()
            };
            Tapes::change(&mut session, moved).unwrap();
        }
        session.settle();
        Tapes::delete(&mut session, 1).unwrap();
        assert_eq!(tapes(&session)[0].name(), "Tape 2");
        session.undo();
        assert_eq!(tapes(&session)[0].to.at, Point::new(4.0, 50.0));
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
        add(&mut session, a, a).unwrap();
        assert!(tapes(&session).is_empty());
        for _ in 0..MOST {
            add(&mut session, a, Point::new(50.0, 50.0)).unwrap();
        }
        let more = add(&mut session, a, Point::new(50.0, 50.0));
        assert!(more.is_err() && tapes(&session).len() == MOST);
    }

    #[test]
    fn tapes_from_a_file_that_make_no_sense_are_refused_and_kept() {
        let on = Point::new(10.0, 10.0);
        let tape = |number, x| Tape {
            number,
            from: End { at: on, on: None },
            to: End {
                at: Point::new(x, 10.0),
                on: None,
            },
        };
        for all in [
            vec![tape(1, 1e9)],
            vec![tape(1, -5.0)],
            vec![tape(0, 50.0)],
            vec![tape(2, 50.0), tape(2, 60.0)],
            (1..=60).map(|n| tape(n, 50.0)).collect(),
        ] {
            let mut session = session();
            session.set_part(Tape::KEY, "", &Tapes { all }).unwrap();
            let before = session.project().clone();
            assert!(Tapes::of(&session).is_err() && columns(&session).is_empty());
            assert!(add(&mut session, on, Point::new(50.0, 50.0)).is_err());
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
        session.set_part(Tape::KEY, "", &later).unwrap();
        let before = session.project().clone();
        assert!(Tapes::of(&session).is_err());
        assert!(add(&mut session, from, to).is_err());
        assert!(Tapes::delete(&mut session, 1).is_err());
        assert_eq!(session.project(), &before);
    }

    /// From the start of a throw to the ball.
    #[test]
    fn a_tape_goes_along_with_an_object_and_leaves_gaps() {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        for frame in 0..6 {
            ball.marks.insert(frame, tracked(frame, 0, 1));
        }
        ball.left_out.insert(3);
        // The rows are those of an object that is there throughout.
        let mut other = ball.clone();
        other.left_out.clear();
        other.name = "Other".into();
        opened.project.objects = vec![other, ball];
        let mut session = Session::new(opened);
        let from = End::fixed(&session, Point::new(100.0, 200.0));
        let to = End {
            at: place(0),
            on: Some(Held {
                name: "Ball".into(),
                frame: 0,
            }),
        };
        super::add(&mut session, from.clone(), to).unwrap();
        let columns = columns(&session);
        let names: Vec<_> = columns.iter().map(|c| c.heading()).collect();
        assert_eq!(names, ["Tape 1 / px", "Tape 1, direction / °"]);
        for frame in 0..6 {
            let length = columns[0].value(frame);
            let Some(length) = length else {
                assert_eq!((frame, columns[1].value(frame)), (3, None));
                continue;
            };
            let line = place(frame) - from.at;
            assert!((length.value() - line.length()).abs() < 1e-9);
            assert!(length.half().is_some_and(|half| half > 0.0));
            let up = (-line.y).atan2(line.x).to_degrees();
            assert!((columns[1].value(frame).unwrap().value() - up).abs() < 1e-9);
        }
        let why = reading(&session, &tapes(&session)[0], 3);
        assert!(why.contains("no point in use"), "{why}");
    }
}
