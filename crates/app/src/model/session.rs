//! One open clip: which step the user is at, and what each step changes.

mod asking;
mod by_hand;
mod change;
mod following;
mod length;
mod play;
mod range;
mod settings;
mod size;
#[cfg(test)]
mod tests;
mod tools;
mod uncertainty;

use super::graph::{Kind, Way};
use super::history::History;
use super::{Clip, Job, Opened, Unit, Version};
use std::path::PathBuf;
use tracker_core::analysis::Analysis;
use tracker_core::fit::{Doubt, Fit};
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice, Project, TrackedObject};

/// How the core begins its note about an object that was lost.
const LOST: &str = "The object was not found in the last";

pub use following::Trouble;
pub use length::End;
pub use play::Speed;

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

/// The graph's numbers, kept until something they depend on changes.
#[derive(Clone, Debug, Default)]
struct Worked {
    revision: Option<u64>,
    analysis: Analysis,
    problem: Option<String>,
    fit: Option<Result<Fit, String>>,
    /// What to be wary of in that curve.
    fit_notes: Vec<String>,
    /// Whether it uses places that may be wrong.
    unchecked: Option<String>,
}

/// Something to know before trusting the results.
#[derive(Clone, Debug, PartialEq)]
pub struct Remark {
    pub text: String,
    /// Whether something may be wrong. The others explain.
    pub is_warning: bool,
}

impl Remark {
    pub fn warning(text: String) -> Self {
        Self {
            text,
            is_warning: true,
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
    speed: Speed,
    looping: bool,
    following: Option<following::Following>,
    asking: asking::Asking,
    trouble: Option<Trouble>,
    /// Whether the last click to track the object found nothing new.
    found_nothing: bool,
    /// The outline while it is being resized.
    resizing: Option<f64>,
    /// A line drawn along something whose length is not yet given.
    draft: Option<(Point, Point)>,
    pub length_text: String,
    pub length_unit: Unit,
    /// The quantity chosen to draw. Until then the clearest one is drawn.
    chosen: Option<(Kind, Way)>,
    worked: Worked,
    tools: tools::Tools,
    jobs: Vec<Job>,
}

impl Session {
    pub fn new(opened: Opened) -> Self {
        let Opened {
            clip,
            mut project,
            file,
            recovered,
        } = opened;
        if project.objects.is_empty() {
            project.objects.push(TrackedObject::new("Object"));
        }
        let marked = |o: &TrackedObject| !o.marks.is_empty();
        let object = project.objects.iter().position(marked).unwrap_or(0);
        let shown = &project.objects[object];
        let step = if marked(shown) {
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
            speed: Speed::default(),
            looping: false,
            following: None,
            asking: asking::Asking::default(),
            trouble: None,
            found_nothing: false,
            resizing: None,
            draft: None,
            length_text: String::new(),
            length_unit: Unit::default(),
            chosen,
            worked: Worked::default(),
            tools: tools::Tools::default(),
            jobs: Vec::new(),
        };
        session.prefill_length();
        session.work();
        session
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
        self.is_settled() && (step != Step::Graph || self.is_done(Step::Object))
    }

    /// Go to a step, to do it or to do it again. Later work is kept.
    pub fn go_to(&mut self, step: Step) {
        if !self.can_go_to(step) {
            return;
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
        if tool == Some(Tool::Mark) {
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

    pub fn analysis(&self) -> &Analysis {
        &self.worked.analysis
    }

    /// All there is to know before trusting the results, warnings first.
    pub fn remarks(&self) -> Vec<Remark> {
        let explains = self.doubts(|doubt| !doubt.is_warning());
        let explains = explains.chain(self.others());
        let explains = explains.map(|text| Remark {
            text,
            is_warning: false,
        });
        let warnings = self.warnings().into_iter().map(Remark::warning);
        warnings.chain(explains).collect()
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

    /// Which object this is, if there are several. Nothing is wrong then.
    fn others(&self) -> Option<String> {
        (self.project().objects.len() > 1).then(|| {
            format!(
                "This project has more objects. Only \"{}\" is shown here, and the rest stay in the project.",
                self.object().name
            )
        })
    }

    /// What could make the numbers wrong or not what they seem, most serious first.
    pub fn warnings(&self) -> Vec<String> {
        let no_curve = match self.fit() {
            Some((_, Err(why))) => Some(why.clone()),
            _ => None,
        };
        // The strip above the video says this until the user goes on, but not while it
        // has the words of a tool.
        let told = self.has_stopped() && self.in_hand().is_none();
        let notes = self.analysis().notes.iter();
        let notes = notes.filter(|note| !(told && note.starts_with(LOST)));
        let of_curve = match self.fit() {
            Some(_) => self.worked.fit_notes.as_slice(),
            None => &[],
        };
        // No doubt about the curve matters more than one about its points.
        let is_drawn = matches!(self.fit(), Some((_, Ok(_))));
        let unchecked = self.worked.unchecked.clone().filter(|_| is_drawn);
        // If it is the wrong object, nothing else matters.
        self.doubts(Doubt::is_about_object)
            .chain(no_curve)
            .chain(unchecked)
            .chain(self.doubts(|doubt| doubt.is_warning() && !doubt.is_about_object()))
            .chain(of_curve.iter().cloned())
            .chain(notes.cloned())
            .collect()
    }

    /// Why there are no numbers, if there are none.
    pub fn problem(&self) -> Option<&str> {
        self.worked.problem.as_deref()
    }

    /// Why there is no graph yet.
    pub fn too_few_points(&self) -> &'static str {
        if self.is_trimmed() && self.object().marks.len() > 1 {
            "Most of the points are left out. Move an end on the tape to use them."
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

    /// Work out the graph again if anything changed.
    fn work(&mut self) {
        let revision = self.history.revision();
        if self.worked.revision == Some(revision) {
            return;
        }
        let object = self.object();
        let (analysis, problem) = match self.project().analyse(object) {
            Ok(analysis) => (analysis, None),
            Err(why) => (Analysis::default(), Some(why.to_string())),
        };
        let fit = object
            .fit
            .filter(|_| problem.is_none())
            .map(|choice| analysis.fit_with_notes(choice));
        let (fit, fit_notes) = match fit {
            Some(Ok((fit, notes))) => (Some(Ok(fit)), notes),
            Some(Err(why)) => (Some(Err(why.to_string())), Vec::new()),
            None => (None, Vec::new()),
        };
        let unchecked = object.fit.and_then(|choice| analysis.unchecked(choice));
        self.worked = Worked {
            revision: Some(revision),
            analysis,
            problem,
            fit,
            fit_notes,
            unchecked,
        };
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
