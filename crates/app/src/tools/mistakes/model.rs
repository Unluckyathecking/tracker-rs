//! What to ask about, and what the user has said is right.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::advice::{Fix, Note, advise};
use tracker_core::calibration::{Calibration, Scale};

pub const KEY: &str = "mistakes";

/// What the user has checked and found right. An answer about a length or a tilt holds
/// only for the one that the project had then. These numbers are only compared, so any
/// that make no sense do no harm.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checked {
    length: Option<KnownLength>,
    /// It was not filmed in slow motion.
    is_full_speed: bool,
    /// Of the axes, in radians.
    tilt: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KnownLength {
    width: f64,
    /// Of a rectangle.
    height: Option<f64>,
    unit: String,
}

impl KnownLength {
    fn of(calibration: &Calibration) -> Option<Self> {
        let (width, height) = match calibration.scale? {
            Scale::Line { length, .. } => (length, None),
            Scale::Rectangle { width, height, .. } => (width, Some(height)),
        };
        let unit = calibration.unit.clone();
        Some(Self {
            width,
            height,
            unit,
        })
    }
}

impl Checked {
    pub fn of(session: &Session) -> Result<Self, String> {
        session.part(KEY)
    }

    pub fn has_answers(&self) -> bool {
        *self != Self::default()
    }

    /// Whether the user has already answered this, for the project as it is now.
    pub fn covers(&self, session: &Session, fix: Fix) -> bool {
        let calibration = &session.project().calibration;
        match fix {
            Fix::CheckScale => self.length.is_some() && self.length == KnownLength::of(calibration),
            Fix::CheckFilmedAt => self.is_full_speed,
            Fix::CheckAxes => self.tilt == Some(calibration.angle),
        }
    }

    /// The user has checked this and it is right.
    pub fn answer(session: &mut Session, fix: Fix) -> Result<(), String> {
        let before = Self::of(session)?;
        let calibration = &session.project().calibration;
        let after = match fix {
            Fix::CheckScale => Self {
                length: KnownLength::of(calibration),
                ..before
            },
            Fix::CheckFilmedAt => Self {
                is_full_speed: true,
                ..before
            },
            Fix::CheckAxes => Self {
                tilt: Some(calibration.angle),
                ..before
            },
        };
        session.set_part(KEY, "answer", &after)
    }

    pub fn forget(session: &mut Session) -> Result<(), String> {
        session.set_part(KEY, "forgetting the answers", &Self::default())
    }
}

/// Everything there is to ask about, answered or not. This can take a while.
pub fn questions(session: &Session) -> Vec<Note> {
    advise(session.project(), session.object(), session.analysis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{FRAMES, RATE, opened, tracked};
    use tracker_core::geom::Point;
    use tracker_core::project::TrackedObject;

    /// The throw of the other tests, with this typed for one metre, played this many
    /// times slower than it was filmed.
    fn session(length: f64, slower: f64) -> Session {
        let mut opened = opened();
        let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 200.0));
        let project = &mut opened.project;
        project.calibration.scale = Some(Scale::Line { a, b, length });
        project.calibration.unit = "m".into();
        project.clip.rate = RATE / slower;
        let mut object = TrackedObject::new("Ball");
        for frame in 0..FRAMES {
            let mut mark = tracked(frame, 0, 0);
            mark.time *= slower;
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
        for time in &mut opened.clip.times {
            *time *= slower;
        }
        Session::new(opened)
    }

    fn fixes(session: &Session) -> Vec<Fix> {
        questions(session).iter().map(|note| note.fix).collect()
    }

    fn is_answered(session: &Session, fix: Fix) -> bool {
        Checked::of(session).unwrap().covers(session, fix)
    }

    #[test]
    fn each_mistake_is_asked_about_and_a_good_clip_is_not() {
        assert_eq!(fixes(&session(1.0, 1.0)), []);
        assert_eq!(fixes(&session(100.0, 1.0)), [Fix::CheckScale]);
        assert_eq!(fixes(&session(1.0, 2.0)), [Fix::CheckFilmedAt]);
        let mut session = session(1.0, 1.0);
        session.turn_axes(0.15);
        assert_eq!(fixes(&session), [Fix::CheckAxes]);
    }

    #[test]
    fn an_answer_is_one_step_to_undo_and_changes_no_number() {
        for (mut session, fix) in [
            (session(100.0, 1.0), Fix::CheckScale),
            (session(1.0, 2.0), Fix::CheckFilmedAt),
            (session(1.0, 1.0), Fix::CheckAxes),
        ] {
            let (before, numbers) = (session.project().clone(), session.analysis().clone());
            assert!(!is_answered(&session, fix));
            Checked::answer(&mut session, fix).unwrap();
            assert!(is_answered(&session, fix), "{fix:?}");
            assert_eq!(session.analysis(), &numbers);
            assert_eq!(session.project().calibration, before.calibration);
            assert_eq!(session.project().filmed_at, before.filmed_at);
            session.undo();
            assert_eq!(session.project(), &before);
            session.redo();
            assert!(is_answered(&session, fix), "{fix:?}");
            Checked::forget(&mut session).unwrap();
            assert!(!is_answered(&session, fix), "{fix:?}");
        }
    }

    /// A length that was right says nothing about the next one.
    #[test]
    fn an_answer_holds_only_for_what_was_checked() {
        let mut session = session(1.0, 1.0);
        Checked::answer(&mut session, Fix::CheckScale).unwrap();
        Checked::answer(&mut session, Fix::CheckAxes).unwrap();
        // Where the line is has no part in it.
        let (a, b) = (Point::new(60.0, 100.0), Point::new(60.0, 200.0));
        for (text, holds) in [("1", true), ("100", false), ("1", true)] {
            session.draw_line(a, b);
            session.length_text = text.into();
            session.set_length();
            assert_eq!(is_answered(&session, Fix::CheckScale), holds, "{text}");
        }
        session.turn_axes(0.15);
        assert!(!is_answered(&session, Fix::CheckAxes));
        assert!(is_answered(&session, Fix::CheckScale));
    }

    #[test]
    fn answers_from_a_later_version_are_left_as_they_are() {
        #[derive(Default, PartialEq, Serialize, Deserialize)]
        struct Later {
            length: Option<LaterLength>,
            is_full_speed: bool,
            tilt: Option<f64>,
        }
        #[derive(PartialEq, Serialize, Deserialize)]
        struct LaterLength {
            width: f64,
            height: Option<f64>,
            unit: String,
            depth: f64,
        }
        let later = Later {
            length: Some(LaterLength {
                width: 1.0,
                height: None,
                unit: "m".into(),
                depth: 2.0,
            }),
            ..Later::default()
        };
        let mut session = session(1.0, 1.0);
        session.set_part(KEY, "", &later).unwrap();
        let before = session.project().clone();
        assert!(Checked::of(&session).is_err());
        assert!(Checked::answer(&mut session, Fix::CheckFilmedAt).is_err());
        assert!(Checked::forget(&mut session).is_err());
        assert_eq!(session.project(), &before);
    }
}
