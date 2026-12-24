//! The graph's numbers, worked out again only when something they depend on changes.

use super::objects::{self, Listed, SHOWN};
use super::zero::Basis;
use super::{Aim, Session};
use tracker_core::analysis::Analysis;
use tracker_core::fit::Fit;

#[derive(Clone, Debug, Default)]
pub(super) struct Worked {
    /// The state of the project, and the object that the rest is about.
    of: Option<(u64, usize)>,
    pub analysis: Analysis,
    pub problem: Option<String>,
    pub fit: Option<Result<Fit, String>>,
    /// What to be wary of in that curve.
    pub fit_notes: Vec<String>,
    /// Whether it uses places that may be wrong.
    pub unchecked: Option<String>,
    pub objects: Vec<Listed>,
    /// The other objects that have marks, by their place in the project.
    pub others: Vec<Other>,
    /// What all of them are measured from.
    basis: Basis,
}

#[derive(Clone, Debug)]
pub(super) struct Other {
    pub place: usize,
    pub analysis: Analysis,
    /// As [`Worked::unchecked`], for the curve that shows once this one is chosen.
    pub unchecked: Option<String>,
}

impl Session {
    /// Work out the graph again if anything changed.
    pub(super) fn work(&mut self) {
        let of = Some((self.history.revision(), self.object));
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
        self.tell_if_moved(&basis);
        self.worked = Worked {
            of,
            analysis,
            problem,
            fit,
            fit_notes,
            unchecked,
            objects,
            others: self.work_out_others(),
            basis,
        };
    }

    /// Say so if a change has moved the zero of other objects, until the next change made
    /// with the graph in sight. Clicks on the video go on before anybody reads it.
    fn tell_if_moved(&mut self, now: &Basis) {
        let revision = self.history.revision();
        if self.worked.of.is_none_or(|(before, _)| before == revision) {
            return;
        }
        let moved = now.moved_since(&self.worked.basis);
        if moved.is_some() || (self.is_settled() && self.aim() == Aim::Nothing) {
            self.moved = moved;
        }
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
