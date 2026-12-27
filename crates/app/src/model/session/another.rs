//! Going on to the next clip of the same experiment.

use super::{LOST, Session};
use crate::model::{Opened, Unit};
use serde::{Serialize, de::DeserializeOwned};
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::geom::Point;
use tracker_core::notation::written;
use tracker_core::project::{Clip, FitChoice, Project, TrackedObject};

/// What the strip above the video asks until the step of the length is done.
#[derive(Clone, Debug)]
pub(super) struct Carried {
    title: String,
    hint: &'static str,
    /// Whether it asks about the line that came along.
    has_line: bool,
    /// What else came along, to say once another line is drawn.
    others: Option<&'static str>,
}

/// The settings of a clip that hold for the next one of the same experiment.
#[derive(Clone, Debug)]
pub(super) struct Setup {
    clip: Clip,
    calibration: Calibration,
    line: Option<(Point, Point)>,
    length_text: String,
    length_unit: Unit,
    filmed_at: Option<f64>,
    window: usize,
    object: TrackedObject,
}

/// What the next clip starts with.
#[derive(Clone, Debug)]
pub(in crate::model) struct Next {
    setup: Setup,
    /// With what the tools keep for it.
    start: Project,
    /// The tool that asked for it, until the others have heard of it.
    asked_by: Option<String>,
    /// Whether the clip that is open is no run.
    is_instead: bool,
}

impl Session {
    /// Ask for a clip to go on with, set up like this one. `part` is what the tool with
    /// this key begins with there. Nothing changes here.
    pub fn ask_for_another<T>(&mut self, key: &str, part: &T) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        self.go_on(self.setup(), key, part, false)
    }

    /// The same for a clip that is no use, such as a wrong one. The next starts as this
    /// one did, because not everything may have fitted here.
    pub fn ask_for_one_instead<T>(&mut self, key: &str, part: &T) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        let setup = self.began.as_deref().cloned();
        self.go_on(setup.unwrap_or_else(|| self.setup()), key, part, true)
    }

    fn go_on<T>(
        &mut self,
        setup: Setup,
        key: &str,
        part: &T,
        is_instead: bool,
    ) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        let mut start = Project::new(setup.clip.clone());
        start.set_part(key, part)?;
        self.another = Some(Box::new(Next {
            setup,
            start,
            asked_by: Some(key.to_owned()),
            is_instead,
        }));
        Ok(())
    }

    /// The tool that has just asked for another clip, and whether it is one instead of this.
    /// Told once, for the other tools to keep theirs.
    pub fn take_going_on(&mut self) -> Option<(String, bool)> {
        let next = self.another.as_mut()?;
        Some((next.asked_by.take()?, next.is_instead))
    }

    /// What the tool with this key begins with on the next clip, if another tool has asked
    /// for one. The clip is not asked for if there is no room for it, as it would be lost.
    pub fn take_along<T>(&mut self, key: &str, part: &T)
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        if let Some(next) = &mut self.another
            && next.start.set_part(key, part).is_err()
        {
            self.another = None;
        }
    }

    pub(in crate::model) fn take_another(&mut self) -> Option<Box<Next>> {
        self.another.take()
    }

    fn setup(&self) -> Setup {
        let (now, object) = (self.project(), self.object());
        // A line that is only drawn will do if there is no other.
        let line = match now.calibration.scale {
            Some(Scale::Line { a, b, .. }) => Some((a, b)),
            _ => self.draft,
        };
        let (length_text, length_unit) = self.known_length();
        Setup {
            clip: now.clip.clone(),
            calibration: now.calibration.clone(),
            line,
            length_text,
            length_unit,
            filmed_at: now.filmed_at,
            window: now.window,
            object: TrackedObject {
                mass: object.mass,
                // The part of the motion is at other times in another clip.
                fit: object.fit.map(|fit| FitChoice {
                    between: None,
                    ..fit
                }),
                ..TrackedObject::new(object.name.clone())
            },
        }
    }

    /// The length in use, or what was typed if there is none.
    fn known_length(&self) -> (String, Unit) {
        let calibration = &self.project().calibration;
        match calibration.scale {
            Some(Scale::Line { length, .. }) => {
                let unit = Unit::from_symbol(&calibration.unit);
                unit.map_or_else(Default::default, |unit| {
                    (written(&length.to_string()), unit)
                })
            }
            _ => (self.length_text.clone(), self.length_unit),
        }
    }

    /// Why the last frames have no points, if the object was lost.
    pub fn lost(&self) -> Option<&str> {
        let mut notes = self.analysis().notes.iter();
        notes
            .find(|note| note.starts_with(LOST))
            .map(String::as_str)
    }

    /// What a change to one object has just done to the zero of the others.
    pub fn zero_moved(&self) -> Option<String> {
        self.worked.moved()
    }

    /// What to ask about the settings from the last clip, and a few words of help.
    pub fn carried(&self) -> Option<(&str, &'static str)> {
        let carried = self.carried.as_ref();
        let carried = carried.filter(|carried| carried.has_line == self.draft.is_some())?;
        Some((&carried.title, carried.hint))
    }

    /// The line is this clip's own now. A camera that has moved has moved the axes too, so
    /// they are still spoken of.
    pub(super) fn drew_own_line(&mut self) {
        self.carried = self.carried.take().and_then(|carried| {
            Some(Carried {
                title: "How long is it really?".into(),
                hint: carried.others?,
                has_line: true,
                ..carried
            })
        });
    }
}

impl Next {
    /// What is lost if the clip that is open is left without saving it.
    pub(in crate::model) fn leaves_behind(&self) -> &'static str {
        if self.is_instead {
            "If you open the next clip now, what you did on this clip is lost. The runs before it are kept."
        } else {
            "If you open the next clip now, the points of this clip are lost. Its numbers stay in the list."
        }
    }

    /// The clip that was chosen, set up like the last one. The length is left for the
    /// user to confirm, because a camera that has moved would make every number wrong.
    pub(in crate::model) fn begin(self, mut opened: Opened) -> Session {
        let Self { setup, start, .. } = self;
        let project = &mut opened.project;
        let size = |clip: &Clip| (clip.width, clip.height);
        let same_size = size(&project.clip) == size(&setup.clip);
        let same_rate = (project.clip.rate / setup.clip.rate - 1.0).abs() < 0.01;
        if same_size {
            project.calibration = Calibration {
                scale: None,
                // They mean nothing without the line that they were on.
                marks_between: Vec::new(),
                // Nor does this without the rectangle that it counts from.
                angle: if setup.calibration.has_rectangle() {
                    0.0
                } else {
                    setup.calibration.angle
                },
                ..setup.calibration.clone()
            };
        }
        if same_rate {
            project.filmed_at = setup.filmed_at;
        }
        project.window = setup.window;
        project.objects = vec![setup.object.clone()];
        project.tools = start.tools;

        let old = &setup.calibration;
        let taken = Taken {
            had_scale: old.scale.is_some() || setup.line.is_some(),
            has_line: same_size && setup.line.is_some(),
            same_size,
            moved_axes: old.origin.is_some() || (old.angle != 0.0 && !old.has_rectangle()),
            has_rectangle: old.has_rectangle(),
            has_lens: old.lens.bulge != 0.0,
            filmed_at: project.filmed_at,
            // Pictures have no speed that could be copied, and ask for their times anyway.
            lost_speed: setup.filmed_at.is_some()
                && !same_rate
                && setup.clip.rate > 0.0
                && project.pictures.is_none(),
        };
        let mut next = Session::new(opened);
        // What came along is nowhere else, if the clip before was not saved.
        next.saved = None;
        next.draft = setup.line.filter(|_| same_size);
        next.length_text.clone_from(&setup.length_text);
        next.length_unit = setup.length_unit;
        next.carried = taken.question();
        next.began = Some(Box::new(setup));
        next
    }
}

/// Axes tilted for one camera would turn a level clip, and its curve would still fit.
const KEPT_AXES: &str = "The axes are from the last clip. Check them on the graph step.";

/// Another phone, or another zoom, bends the picture in another way.
const KEPT_LENS: &str = "The lens correction is from the last clip. Check it with the camera \
     correction under Tools, and the axes on the graph step.";
const LOST_LENS: &str = "It is another size. Correct the lens again too.";
const LOST_RECTANGLE: &str = "Place the rectangle again with the camera correction under Tools.";
const LOST_RECTANGLE_KEPT_ZERO: &str = "Place the rectangle again with the camera correction \
     under Tools. The zero point is from the last clip. Check it on the graph step.";
const LOST_RECTANGLE_AND_ZERO: &str = "Place the rectangle again with the camera correction \
     under Tools, and the zero point on the graph step.";
const LOST_RECTANGLE_KEPT_LENS: &str = "Place the rectangle again with the camera correction \
     under Tools. The lens correction is from the last clip. Check it there, and the axes on \
     the graph step.";
const LOST_BOTH: &str = "It is another size. Place the rectangle and correct the lens again, both \
     with the camera correction under Tools.";

/// What came along, and what could not.
struct Taken {
    had_scale: bool,
    has_line: bool,
    same_size: bool,
    moved_axes: bool,
    has_rectangle: bool,
    /// Whether the lens was corrected.
    has_lens: bool,
    filmed_at: Option<f64>,
    lost_speed: bool,
}

impl Taken {
    /// What to ask, if a wrong answer would make the numbers wrong.
    fn question(&self) -> Option<Carried> {
        let (title, hint) = if self.has_line {
            self.of_the_line()
        } else if self.had_scale {
            self.of_a_new_line()
        } else {
            self.of_the_rest()?
        };
        // With a line drawn after it, the rectangle is of no more use.
        let has_lost = self.has_rectangle && !self.has_line;
        let hint = match (self.has_lens, self.same_size) {
            (true, true) if has_lost => LOST_RECTANGLE_KEPT_LENS,
            (true, false) if has_lost => LOST_BOTH,
            (true, true) => KEPT_LENS,
            (true, false) => LOST_LENS,
            (false, _) => hint,
        };
        Some(Carried {
            title,
            hint,
            has_line: self.has_line,
            others: self.others(),
        })
    }

    fn others(&self) -> Option<&'static str> {
        if self.has_lens && self.same_size {
            return Some(KEPT_LENS);
        }
        match (self.same_size && self.moved_axes, self.filmed_at.is_some()) {
            (true, true) => Some("The axes and filming speed are from the last clip. Check both."),
            (true, false) => Some(KEPT_AXES),
            (false, true) => Some("The filming speed is from the last clip."),
            (false, false) => None,
        }
    }

    fn of_the_line(&self) -> (String, &'static str) {
        let title = match self.filmed_at {
            Some(rate) => {
                let rate = written(&rate.to_string());
                format!("Does the line fit, and was this filmed at {rate} frames a second too?")
            }
            None if self.lost_speed => "Does this line fit? Set slow motion again.".into(),
            None => "Does this line still fit?".into(),
        };
        let hint = if self.moved_axes {
            "The line and axes are from the last clip. Check the axes on the graph step too."
        } else {
            "From the last clip. Drag the ends if they moved."
        };
        (title, hint)
    }

    fn of_a_new_line(&self) -> (String, &'static str) {
        let title = match self.filmed_at {
            Some(rate) => {
                let rate = written(&rate.to_string());
                format!("Draw the line again. Was this filmed at {rate} frames a second too?")
            }
            None if self.lost_speed => "Draw the line and set slow motion again.".into(),
            None if self.has_rectangle => "Set the scale again for this clip.".into(),
            None => "Draw the line again for this clip.".into(),
        };
        if self.has_rectangle {
            let hint = match (self.moved_axes, self.same_size) {
                (true, true) => LOST_RECTANGLE_KEPT_ZERO,
                (true, false) => LOST_RECTANGLE_AND_ZERO,
                (false, _) => LOST_RECTANGLE,
            };
            return (title, hint);
        }
        let hint = match (self.same_size, self.moved_axes) {
            (true, true) => KEPT_AXES,
            (true, false) => "The scale of the last clip cannot be copied.",
            (false, true) => "It is another size. Place the axes again too.",
            (false, false) => "It is another size than the last one.",
        };
        (title, hint)
    }

    /// Without a scale before, there is no line to speak of.
    fn of_the_rest(&self) -> Option<(String, &'static str)> {
        let hint = match (self.same_size, self.moved_axes) {
            (true, true) => KEPT_AXES,
            (false, true) => "This clip is another size, so place the axes again too.",
            _ if self.lost_speed => "Its frame rate is not that of the last clip.",
            _ => "The filming speed is from the last clip.",
        };
        let title = match self.filmed_at {
            Some(rate) => {
                let rate = written(&rate.to_string());
                format!("Was this filmed at {rate} frames a second too?")
            }
            None if self.lost_speed => "Set slow motion again for this clip.".into(),
            None if !self.moved_axes && self.has_lens => "Is this the same camera?".into(),
            None if !self.moved_axes => return None,
            None if self.same_size => "Do the axes still fit?".into(),
            None => "Place the axes again for this clip.".into(),
        };
        Some((title, hint))
    }
}
