//! One open clip: which step the user is at, and what each step changes.

mod length;
mod marks;
mod play;
#[cfg(test)]
mod tests;

use super::graph::{Kind, Way};
use super::history::History;
use super::{Clip, Job, Opened, Unit};
use std::path::PathBuf;
use tracker_core::analysis::Analysis;
use tracker_core::fit::{Fit, Model};
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice, Project};

pub use length::End;
pub use marks::Trouble;

/// Labels of changes that undo needs to tell apart.
const SET_LENGTH: &str = "known length";

/// The steps after opening a video, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Length,
    Object,
    Graph,
}

/// Something chosen to do on the video once there is a graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Click the object to track it from the frame shown.
    Follow,
    /// Click to put a point in the frame shown.
    Place,
}

/// What a click on the video means now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Nothing,
    Length,
    Follow,
    Place,
}

/// The graph's numbers, kept until something they depend on changes.
#[derive(Clone, Debug, Default)]
struct Worked {
    revision: Option<u64>,
    analysis: Analysis,
    problem: Option<String>,
    fit: Option<Result<Fit, String>>,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub clip: Clip,
    /// Where the project is saved, once it has been.
    pub file: Option<PathBuf>,
    history: History,
    /// The state that is on disk, and the one on its way there.
    saved: Option<u64>,
    saving: Option<u64>,
    step: Step,
    tool: Option<Tool>,
    /// The frame asked for. The picture may take a moment to arrive.
    frame: usize,
    /// Seconds into the clip while playing.
    playing: Option<f64>,
    following: Option<marks::Following>,
    trouble: Option<Trouble>,
    /// A line drawn along something whose length is not yet given.
    draft: Option<(Point, Point)>,
    pub length_text: String,
    pub length_unit: Unit,
    /// The quantity chosen to draw. Until then the clearest one is drawn.
    chosen: Option<(Kind, Way)>,
    worked: Worked,
    jobs: Vec<Job>,
}

impl Session {
    pub fn new(opened: Opened) -> Self {
        let Opened {
            clip,
            mut project,
            file,
        } = opened;
        // A project can come from anywhere, so believe only frames that exist.
        project.marks.split_off(&clip.times.len());
        let step = if !project.marks.is_empty() {
            Step::Graph
        } else if project.calibration.scale.is_some() {
            Step::Object
        } else {
            Step::Length
        };
        let frame = project.marks.keys().next().copied().unwrap_or(0);
        let chosen = project.fit.map(|fit| (Kind::Position, Way::from(fit.axis)));
        let history = History::new(project);
        let mut session = Self {
            clip,
            saved: Some(history.revision()),
            saving: None,
            file,
            history,
            step,
            tool: None,
            frame,
            playing: None,
            following: None,
            trouble: None,
            draft: None,
            length_text: String::new(),
            length_unit: Unit::default(),
            chosen,
            worked: Worked::default(),
            jobs: Vec::new(),
        };
        session.prefill_length();
        session.work();
        session
    }

    pub fn project(&self) -> &Project {
        self.history.now()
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
        let project = self.project();
        match step {
            Step::Length => project.calibration.scale.is_some(),
            Step::Object => !project.marks.is_empty(),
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
        self.tool = None;
        self.draft = None;
        self.pause();
        match step {
            Step::Length => self.prefill_length(),
            Step::Object => {
                if let Some(first) = self.project().marks.keys().next().copied() {
                    self.show(first);
                }
            }
            Step::Graph => {}
        }
    }

    pub fn use_tool(&mut self, tool: Option<Tool>) {
        self.pause();
        self.tool = tool;
    }

    pub fn aim(&self) -> Aim {
        if !self.is_settled() {
            return Aim::Nothing;
        }
        match (self.tool, self.step) {
            (Some(Tool::Place), _) => Aim::Place,
            (Some(Tool::Follow), _) | (None, Step::Object) => Aim::Follow,
            (None, Step::Length) => Aim::Length,
            (None, Step::Graph) if self.trouble.is_some() => Aim::Follow,
            (None, Step::Graph) => Aim::Nothing,
        }
    }

    // Changes.

    fn edit(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        self.history.edit(label, change);
        self.work();
    }

    fn adjust(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        self.history.adjust(label, change);
        self.work();
    }

    /// The drag has ended, so the next one is a new step to undo.
    pub fn settle(&mut self) {
        self.history.settle();
    }

    pub fn can_undo(&self) -> Option<&'static str> {
        if self.draft.is_some() {
            return Some("line");
        }
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> Option<&'static str> {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        if self.draft.take().is_some() {
            return;
        }
        self.stop();
        let undone = self.history.undo();
        self.after_time_travel(undone);
    }

    pub fn redo(&mut self) {
        self.draft = None;
        self.stop();
        let redone = self.history.redo();
        self.after_time_travel(redone);
    }

    /// Put the user where the project now stands.
    fn after_time_travel(&mut self, change: Option<&'static str>) {
        if change.is_none() {
            return;
        }
        self.trouble = None;
        self.tool = None;
        self.work();
        let project = self.project();
        let (marked, scaled) = (
            !project.marks.is_empty(),
            project.calibration.scale.is_some(),
        );
        self.step = match self.step {
            _ if !marked && !scaled && change == Some(SET_LENGTH) => Step::Length,
            _ if !marked && scaled => Step::Object,
            Step::Graph if !marked => Step::Object,
            Step::Object if marked => Step::Graph,
            step => step,
        };
        self.prefill_length();
    }

    pub fn is_unsaved(&self) -> bool {
        self.saved != Some(self.history.revision())
    }

    pub(super) fn is_being_saved(&mut self) {
        self.saving = Some(self.history.revision());
    }

    pub(super) fn was_saved(&mut self, file: PathBuf) {
        self.saved = self.saving.take();
        self.file = Some(file);
    }

    /// Move the zero point of the axes.
    pub fn move_zero(&mut self, to: Point) {
        let to = self.inside(to);
        self.adjust("zero point", |p| p.calibration.origin = to);
    }

    /// Turn the axes, in radians anticlockwise.
    pub fn turn_axes(&mut self, angle: f64) {
        if angle.is_finite() {
            self.adjust("direction of the axes", |p| p.calibration.angle = angle);
        }
    }

    pub fn set_window(&mut self, window: usize) {
        self.adjust("smoothing", |p| p.window = window);
    }

    /// Frames a second when filmed, for a clip that plays in slow motion.
    pub fn set_filmed_at(&mut self, rate: Option<f64>) {
        let rate = rate.filter(|r| r.is_finite() && *r > 0.0);
        self.adjust("filming speed", |p| {
            // Keep a chosen stretch of the motion on the same points.
            let before = p.time_scale();
            p.filmed_at = rate;
            let change = p.time_scale() / before;
            if let Some(between) = p.fit.as_mut().and_then(|f| f.between.as_mut()) {
                *between = (between.0 * change, between.1 * change);
            }
        });
    }

    /// Draw a best-fit curve through the position being shown, or none.
    pub fn set_curve(&mut self, model: Option<Model>) {
        let Some(axis) = self.way().axis() else {
            return;
        };
        self.edit("best fit", |p| {
            p.fit = model.map(|model| FitChoice {
                axis,
                model,
                between: p.fit.and_then(|f| f.between),
            });
        });
    }

    /// Fit only between two times, in the seconds of the graph.
    pub fn set_stretch(&mut self, between: Option<(f64, f64)>) {
        self.adjust("part of the motion", |p| {
            if let Some(fit) = &mut p.fit {
                fit.between = between.map(|(a, b)| (a.min(b), a.max(b)));
            }
        });
    }

    // What is drawn.

    pub fn kind(&self) -> Kind {
        self.chosen.map_or(Kind::Position, |c| c.0)
    }

    pub fn way(&self) -> Way {
        self.chosen
            .map_or_else(|| Way::clearest(&self.worked.analysis.rows), |c| c.1)
    }

    /// Choose what to draw. A best-fit curve moves with it from x to y.
    pub fn draw(&mut self, kind: Kind, way: Way) {
        let way = match (kind, way) {
            (Kind::Position, Way::Overall) => Way::clearest(&self.worked.analysis.rows),
            _ => way,
        };
        self.chosen = Some((kind, way));
        let fitted = self.project().fit.map(|f| Way::from(f.axis));
        if let (Some(axis), true) = (way.axis(), fitted.is_some_and(|f| f != way)) {
            let turn = |p: &mut Project| {
                if let Some(fit) = &mut p.fit {
                    fit.axis = axis;
                }
            };
            if self.is_settled() {
                self.edit("best fit", turn);
            } else {
                // Points still arriving belong to the same step as those before.
                self.history.extend(turn);
            }
        }
    }

    pub fn analysis(&self) -> &Analysis {
        &self.worked.analysis
    }

    /// Why there are no numbers, if there are none.
    pub fn problem(&self) -> Option<&str> {
        self.worked.problem.as_deref()
    }

    pub fn fit(&self) -> Option<(Axis, &Result<Fit, String>)> {
        Some((self.project().fit?.axis, self.worked.fit.as_ref()?))
    }

    /// Work out the graph again if anything changed.
    fn work(&mut self) {
        let revision = self.history.revision();
        if self.worked.revision == Some(revision) {
            return;
        }
        let project = self.history.now();
        let (analysis, problem) = match project.analyse() {
            Ok(analysis) => (analysis, None),
            Err(why) => (Analysis::default(), Some(why.to_string())),
        };
        let fit = project
            .fit
            .filter(|_| problem.is_none())
            .map(|choice| analysis.fit(choice).map_err(|why| why.to_string()));
        self.worked = Worked {
            revision: Some(revision),
            analysis,
            problem,
            fit,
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
