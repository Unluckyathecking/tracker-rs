//! The graph's numbers, worked out again only when something they depend on changes.

use super::objects::{self, Listed, SHOWN};
use super::zero::Basis;
use super::{Aim, Session};
use std::sync::Arc;
use tracker_core::analysis::Analysis;
use tracker_core::fit::Fit;
use tracker_core::notation::{self, Notation};
use tracker_core::steady::Steady;

#[derive(Clone, Debug, Default)]
pub(super) struct Worked {
    /// The state of the project, the object that the rest is about, and how numbers are
    /// written in the notes.
    of: Option<(u64, usize, Notation)>,
    pub analysis: Analysis,
    pub problem: Option<String>,
    /// How the camera moved, if somebody said that it did.
    pub steady: Option<Result<Arc<Steady>, String>>,
    pub fit: Option<Result<Fit, String>>,
    /// What to be wary of in that curve.
    pub fit_notes: Vec<String>,
    /// Whether it uses places that may be wrong.
    pub unchecked: Option<String>,
    pub objects: Vec<Listed>,
    /// The other objects that have marks, by their place in the project.
    pub others: Vec<Other>,
    /// The step to undo that this came with.
    step: u64,
    /// What all of them are measured from.
    basis: Basis,
    /// What they were measured from before a change to one of them moved that, for as
    /// long as it is told.
    pub before: Option<Basis>,
}

impl Worked {
    /// What a change to one object did to the zero of the others. It is put into words
    /// from how things stand now, so that it is never about what has gone since.
    pub fn moved(&self) -> Option<String> {
        self.basis.moved_since(self.before.as_ref()?)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Other {
    pub place: usize,
    pub analysis: Analysis,
    /// As [`Worked::unchecked`], for the curve that shows once this one is chosen.
    pub unchecked: Option<String>,
}

impl Session {
    /// Show all numbers as this project and this person want them. For the start of each
    /// picture of the window, as another project may have been open in the last one.
    pub fn follow_notation(&mut self) {
        self.work();
    }

    /// Work out the graph again if anything changed.
    pub(super) fn work(&mut self) {
        notation::set_units(self.project().units());
        self.read_limits();
        self.read_stack();
        let of = Some((self.history.content(), self.object, notation::now()));
        if self.worked.of == of {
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
        let objects = objects::listed(self.project());
        let basis = Basis::of(self.project(), &objects);
        let before = self.before_it_moved(&basis);
        self.worked = Worked {
            of,
            analysis,
            problem,
            steady: self.work_out_camera(),
            fit,
            fit_notes,
            unchecked,
            objects,
            others: self.work_out_others(),
            step: self.history.step(),
            basis,
            before,
        };
    }

    /// What things were measured from before the zero moved, if that is still to be told.
    /// It is until the next change made with the graph in sight: clicks on the video go
    /// on before anybody reads it, and all that a run finds is one change.
    fn before_it_moved(&self, now: &Basis) -> Option<Basis> {
        let last = &self.worked;
        if now.moved_since(&last.basis).is_some() {
            return Some(last.basis.clone());
        }
        let is_seen = self.is_settled() && self.aim() == Aim::Nothing;
        let goes_on = last.step == self.history.step() || !is_seen;
        let before = last.before.as_ref().filter(|_| goes_on)?;
        now.moved_since(before)?;
        Some(before.clone().renamed(now))
    }

    fn work_out_camera(&self) -> Option<Result<Arc<Steady>, String>> {
        self.project()
            .steady()
            .map_err(|why| why.to_string())
            .transpose()
    }

    /// What is wrong with the scale or the axes is wrong for all, and told once.
    fn work_out_others(&self) -> Vec<Other> {
        let objects = self.project().objects.iter().enumerate().take(SHOWN);
        let others = objects.filter(|(place, o)| *place != self.object && !o.marks.is_empty());
        others
            .filter_map(|(place, object)| {
                let analysis = self.project().analyse(object).ok()?;
                let unchecked = object.fit.and_then(|choice| analysis.unchecked(choice));
                Some(Other {
                    place,
                    analysis,
                    unchecked,
                })
            })
            .collect()
    }
}
