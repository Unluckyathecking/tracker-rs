//! The graph's numbers, worked out again only when something they depend on changes.

use super::Session;
use super::objects::{self, Listed, SHOWN};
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
        self.worked = Worked {
            of,
            analysis,
            problem,
            fit,
            fit_notes,
            unchecked,
            objects: objects::listed(self.project()),
            others: self.work_out_others(),
        };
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
