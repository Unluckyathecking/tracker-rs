//! One open clip: which step the user is at, and what each step changes.

mod another;
mod asking;
mod bounces;
mod by_circle;
mod by_hand;
mod camera;
mod change;
mod drawings;
mod effects;
mod estimated;
mod following;
mod kept;
mod length;
mod limits;
mod line;
mod moving;
mod objects;
mod picture;
mod play;
mod points;
mod range;
mod settings;
mod size;
mod stack;
mod stepping;
mod table;
#[cfg(test)]
mod tests;
mod to_check;
mod tools;
mod trails;
mod uncertainty;
mod worked;
mod zero;

use super::graph::{Kind, Way};
use super::history::History;
use super::{Clip, Job, Opened, Unit, Version};
use std::path::PathBuf;
use tracker_core::analysis::{Analysis, Distance};
use tracker_core::fit::{Doubt, Fit};
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice, Project, TrackedObject};

/// How the core begins its note about an object that was lost.
const LOST: &str = "The object was not found in the last";

pub(super) use another::Next;
pub use camera::Corrected;
pub use effects::Painted;
pub use estimated::{Estimated, Estimates};
pub use following::Trouble;
pub use kept::LOOKS;
pub use length::{End, LineBefore};
pub use limits::{Limits, Range, moved, read_end, zoomed};
pub use objects::Listed;
pub use points::{Among, Placing};
pub use stack::MOST as MOST_GRAPHS;
use stepping::Lag;
pub use stepping::Pace;

/// The steps after opening a video, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Length,
    Object,
    Graph,
}

/// The two ways to say where the object is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Click the object once, and it is followed from the frame shown.
    #[default]
    Follow,
    /// Click the object in one frame after another.
    Mark,
}

/// What a click on the video means now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Nothing,
    Length,
    Object(Tool),
    /// Choose one of the outlines on show.
    Outline,
    /// Draw a circle round the object, from its middle to its edge.
    Circle,
    /// Whatever it means to the tool from the list that is in hand.
    InHand,
}

/// Something to know before trusting the results.
#[derive(Clone, Debug, PartialEq)]
pub struct Remark {
    pub text: String,
    /// Whether something may be wrong. The others explain.
    pub is_warning: bool,
    /// Whether it has to be in sight beside the numbers though it is no warning.
    pub is_advice: bool,
}

impl Remark {
    pub fn warning(text: String) -> Self {
        Self {
            text,
            is_warning: true,
            is_advice: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Session {
    pub clip: Clip,
    /// Where the project is saved, once it has been.
    pub file: Option<PathBuf>,
    history: History,
    /// The state that is on disk.
    saved: Option<u64>,
    /// The object being shown and measured, by its place in the project.
    object: usize,
    step: Step,
    /// What was picked up to use on the video, until it is put down.
    tool: Option<Tool>,
    /// Whether the user is marking by hand. Still so after the last frame, which puts
    /// the tool down by itself.
    marking: bool,
    /// The way chosen last, for the next time that a click is needed.
    way_to_mark: Tool,
    /// Frames from one mark by hand to the next, if the user has set it.
    every: Option<usize>,
    /// The frame asked for. The picture may take a moment to arrive.
    frame: usize,
    /// Seconds into the clip while playing.
    playing: Option<f64>,
    pace: Pace,
    lag: Lag,
    following: Option<following::Following>,
    asking: asking::Asking,
    trouble: Option<Trouble>,
    /// Whether the last click to track the object found nothing new.
    found_nothing: bool,
    /// The outline while it is being resized.
    resizing: Option<f64>,
    /// A line drawn along something whose length is not yet given.
    draft: Option<(Point, Point)>,
    /// The frame that it was drawn in.
    draft_in: usize,
    /// Whether a new line was finished, so that what is typed is for it.
    draft_waits: bool,
    /// How far away that was, if the user has said so.
    asked: Distance,
    pub length_text: String,
    pub length_unit: Unit,
    /// The quantity chosen to draw. Until then the clearest one is drawn.
    chosen: Option<(Kind, Way)>,
    worked: worked::Worked,
    limits: limits::Read,
    stack: stack::Read,
    /// Why the last change to the objects was not made.
    refused: Option<String>,
    tools: tools::Tools,
    effects: effects::Effects,
    /// What the next clip should start with, once it has been asked for.
    another: Option<Box<Next>>,
    /// What this clip started with, if it came after another.
    began: Option<Box<another::Setup>>,
    /// What to ask about the settings that came from the clip before.
    carried: Option<another::Carried>,
    jobs: Vec<Job>,
}

const STEPPED_OVER: &str =
    "The steps go past most of the points. Make the step size smaller to use them.";

const MOSTLY_LEFT_OUT: &str =
    "Most of the points are left out. Move an end on the tape to use them.";

impl Session {
    pub fn new(opened: Opened) -> Self {
        let Opened {
            clip,
            mut project,
            file,
            recovered,
        } = opened;
        if project.objects.is_empty() {
            project.objects.push(TrackedObject::new(objects::FIRST));
        }
        let object = objects::best(&project);
        let shown = &project.objects[object];
        let step = if !shown.marks.is_empty() {
            Step::Graph
        } else if project.calibration.scale.is_some() {
            Step::Object
        } else {
            Step::Length
        };
        let start = project.range.map_or(0, |range| range.start);
        let first = shown.marks.range(start..).next();
        let frame = first.map_or(start, |(frame, _)| *frame);
        let chosen = shown.fit.map(|fit| (Kind::Position, Way::from(fit.axis)));
        let history = History::new(project);
        let mut session = Self {
            clip,
            saved: recovered.is_none().then(|| history.revision()),
            file,
            history,
            object,
            step,
            tool: None,
            marking: false,
            way_to_mark: Tool::default(),
            every: None,
            frame,
            playing: None,
            pace: Pace::default(),
            lag: Lag::default(),
            following: None,
            asking: asking::Asking::default(),
            trouble: None,
            found_nothing: false,
            resizing: None,
            draft: None,
            draft_in: 0,
            draft_waits: false,
            asked: Distance::default(),
            length_text: String::new(),
            length_unit: Unit::default(),
            chosen,
            worked: worked::Worked::default(),
            limits: limits::Read::default(),
            stack: stack::Read::default(),
            refused: None,
            tools: tools::Tools::default(),
            effects: effects::Effects::default(),
            another: None,
            began: None,
            carried: None,
            jobs: Vec::new(),
        };
        session.prefill_length();
        session.work();
        session
    }

    /// A project that is in no file of ours, even as it is now.
    pub fn unsaved(opened: Opened) -> Self {
        Self {
            saved: None,
            ..Self::new(opened)
        }
    }

    pub fn project(&self) -> &Project {
        self.history.now()
    }

    /// The object being measured.
    pub fn object(&self) -> &TrackedObject {
        &self.project().objects[self.object]
    }

    pub fn step(&self) -> Step {
        self.step
    }

    pub fn tool(&self) -> Option<Tool> {
        self.tool
    }

    /// Whether changes may be made. Not while points are still arriving.
    pub fn is_settled(&self) -> bool {
        self.following.is_none()
    }

    /// Whether a step has been done, so that it can be ticked off.
    pub fn is_done(&self, step: Step) -> bool {
        match step {
            Step::Length => self.project().calibration.scale.is_some(),
            Step::Object => !self.object().marks.is_empty(),
            Step::Graph => false,
        }
    }

    /// Whether a step can be gone to yet.
    pub fn can_go_to(&self, step: Step) -> bool {
        self.is_settled() && (step != Step::Graph || self.has_points())
    }

    /// Go to a step, to do it or to do it again. Later work is kept.
    pub fn go_to(&mut self, step: Step) {
        if !self.can_go_to(step) {
            return;
        }
        if step == Step::Graph && !self.is_done(Step::Object) {
            // An object was added and then left without a click.
            self.take(self.best_to_show());
        }
        self.step = step;
        self.put_away();
        self.put_down();
        self.draft = None;
        self.pause();
        match step {
            Step::Length => self.prefill_length(),
            Step::Object => {
                let start = self.used_part().0;
                if let Some((&first, _)) = self.object().marks.range(start..).next() {
                    self.show(first);
                }
            }
            Step::Graph => {}
        }
    }

    /// Pick up a way to mark the object, or put it down. The choice is kept, so the
    /// next click that is needed means the same.
    pub fn use_tool(&mut self, tool: Option<Tool>) {
        self.pause();
        self.put_away();
        self.stop_asking();
        self.tool = tool;
        self.marking = tool == Some(Tool::Mark);
        if let Some(tool) = tool {
            self.way_to_mark = tool;
        }
        if tool == Some(Tool::Mark) && !self.would_count(self.frame) {
            self.show_used();
        }
    }

    fn put_down(&mut self) {
        self.stop_asking();
        self.tool = None;
        self.marking = false;
    }

    pub fn aim(&self) -> Aim {
        if !self.is_settled() {
            // Marking by hand stops the run. Nothing else is taken meanwhile.
            return match self.tool {
                Some(Tool::Mark) => Aim::Object(Tool::Mark),
                _ => Aim::Nothing,
            };
        }
        if self.in_hand().is_some() {
            return Aim::InHand;
        }
        if let Some(asked) = self.asked_aim() {
            return asked;
        }
        match (self.tool, self.step) {
            (Some(tool), _) => Aim::Object(tool),
            (None, Step::Length) => Aim::Length,
            (None, Step::Object) => Aim::Object(self.way_to_mark),
            (None, Step::Graph) if self.trouble().is_some() => Aim::Object(self.way_to_mark),
            (None, Step::Graph) => Aim::Nothing,
        }
    }

    /// The video was clicked while showing `frame`.
    pub fn click(&mut self, frame: usize, at: Point) {
        match self.aim() {
            Aim::Object(Tool::Follow) => self.ask_about(frame, at),
            Aim::Object(Tool::Mark) => self.mark(frame, at),
            Aim::Outline => self.answer(frame, at),
            // The circle was on the wrong thing, and tracking gets no further here.
            Aim::Circle if self.was_lost_at_once() => self.mark(frame, at),
            Aim::Length | Aim::Circle | Aim::Nothing | Aim::InHand => {}
        }
    }

    /// Whether anything has changed since it was saved.
    pub fn is_unsaved(&self) -> bool {
        self.saved != Some(self.history.revision())
    }

    /// What a save starting now holds. `clip` tells this clip from others.
    pub fn version(&self, clip: u64) -> Version {
        Version {
            clip,
            revision: self.history.revision(),
        }
    }

    /// The project is now on disk as it was in `version`.
    pub fn was_saved(&mut self, file: PathBuf, version: Version) {
        self.saved = Some(version.revision);
        self.file = Some(file);
    }

    /// The video has this name from now on, whatever is undone. If `counts`, work that is
    /// not saved becomes other work by that, so that the copy kept of it has the name too.
    pub fn video_is_called(&mut self, name: &str, counts: bool) {
        if self.history.now().clip.name == name {
            return;
        }
        name.clone_into(&mut self.clip.name);
        self.history.rename_clip(name);
        if counts && self.is_unsaved() {
            self.history.extend(|_| {});
        }
    }

    pub fn analysis(&self) -> &Analysis {
        &self.worked.analysis
    }

    /// All there is to know before trusting the results, warnings first.
    pub fn remarks(&self) -> Vec<Remark> {
        let explains = self.doubts(|doubt| !doubt.is_warning());
        let explains = explains.map(|text| Remark {
            text,
            is_warning: false,
            is_advice: false,
        });
        let warnings = self.warnings().into_iter().map(Remark::warning);
        warnings.chain(self.advice()).chain(explains).collect()
    }

    /// What to do about a curve through places of an object that only moved fast. Students
    /// would stop reading warnings if every fall that is right had one.
    fn advice(&self) -> impl Iterator<Item = Remark> {
        let own = self.unchecked().filter(|_| self.is_check_advice());
        let speed = self.speed_doubt().map(String::from);
        let all = speed.into_iter().chain(own).chain(self.advice_on_others());
        all.map(|text| Remark {
            text: format!("Note: {text}"),
            is_warning: false,
            is_advice: true,
        })
    }

    /// What the core says about places that the curve uses and nobody has checked.
    fn unchecked(&self) -> Option<String> {
        let is_drawn = matches!(self.fit(), Some((_, Ok(_))));
        self.worked.unchecked.clone().filter(|_| is_drawn)
    }

    /// What the core doubts about the object, and about the curve if there is one.
    fn doubts(&self, kind: fn(Doubt) -> bool) -> impl Iterator<Item = String> {
        let fit = self.fit().and_then(|(_, fit)| fit.as_ref().ok());
        let all = fit.map_or(&self.analysis().doubts, |fit| &fit.doubts);
        // While it is still being followed, an object at rest may be about to move.
        let is_early = !self.is_settled();
        all.iter()
            .filter(move |doubt| kind(**doubt) && doubt.is_worth_saying(all))
            .filter(move |doubt| !(is_early && doubt.is_about_object()))
            .map(ToString::to_string)
    }

    /// What could make the numbers wrong or not what they seem, most serious first.
    pub fn warnings(&self) -> Vec<String> {
        // No doubt about the curve matters more than one about its points.
        let unchecked = self.unchecked().filter(|_| !self.is_check_advice());
        let no_curve = match self.fit() {
            Some((_, Err(why))) => Some(why.clone()),
            _ => None,
        };
        // The strip above the video says this until the user goes on, but not while it
        // has the words of a tool.
        let told = self.has_stopped() && self.in_hand().is_none();
        let notes = self.analysis().notes.iter();
        let doubt = &self.analysis().distance_doubt;
        let notes = notes.filter(|note| !(told && note.starts_with(LOST)));
        let notes = notes.filter(|note| self.measured_from() != Some(note.as_str()));
        let notes = notes.filter(|note| doubt.as_ref() != Some(*note));
        let of_curve = match self.fit() {
            Some(_) => self.worked.fit_notes.as_slice(),
            None => &[],
        };
        let refused = self.refused.iter().cloned();
        // If it is the wrong object, nothing else matters.
        refused
            .chain(self.doubts(Doubt::is_about_object))
            .chain(self.worked.moved())
            .chain(self.left_out_beside_others())
            .chain(no_curve)
            .chain(unchecked)
            .chain(doubt.clone())
            .chain(self.doubts(|doubt| doubt.is_warning() && !doubt.is_about_object()))
            .chain(of_curve.iter().cloned())
            .chain(notes.cloned())
            .chain(self.notes_on_others())
            .collect()
    }

    /// The graph itself says this if it is empty, but not while it shows other objects.
    fn left_out_beside_others(&self) -> Option<String> {
        let is_told = self.points_used() < 2 && self.has_several() && self.is_mostly_left_out();
        is_told.then(|| format!("{}: {MOSTLY_LEFT_OUT}", self.chosen_object().name))
    }

    /// Why there are no numbers, if there are none.
    pub fn problem(&self) -> Option<&str> {
        self.worked.problem.as_deref()
    }

    /// Why there is no graph yet.
    pub fn too_few_points(&self) -> &'static str {
        if self.is_mostly_left_out() {
            MOSTLY_LEFT_OUT
        } else if self.points_used() < 2 && self.object().marks.len() > 1 && self.step_size() > 1 {
            STEPPED_OVER
        } else {
            "The graph starts after a few points."
        }
    }

    /// The curve asked for, if it belongs to the graph on show. The size of a velocity
    /// has none, as curves are fitted along one axis.
    pub fn curve_chosen(&self) -> Option<FitChoice> {
        let fit = self.object().fit?;
        (self.way().axis() == Some(fit.axis)).then_some(fit)
    }

    /// The curve on show, or why there is none.
    pub fn fit(&self) -> Option<(Axis, &Result<Fit, String>)> {
        Some((self.curve_chosen()?.axis, self.worked.fit.as_ref()?))
    }

    /// Jobs to start, once.
    pub fn take_jobs(&mut self) -> Vec<Job> {
        std::mem::take(&mut self.jobs)
    }

    fn inside(&self, p: Point) -> Point {
        let (w, h) = (self.clip.width as f64, self.clip.height as f64);
        Point::new(p.x.clamp(0.0, w), p.y.clamp(0.0, h))
    }
}
