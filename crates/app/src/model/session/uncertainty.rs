//! What the uncertainties on show stand for, in the words of the core.

use super::Session;
use crate::model::main_parameter;
use tracker_core::fit::Fit;
use tracker_core::project::FitChoice;

impl Session {
    fn curve_numbers(&self) -> Option<(FitChoice, &Fit)> {
        let (_, fit) = self.fit()?;
        Some((self.curve_chosen()?, fit.as_ref().ok()?))
    }

    /// What could be wrong with every length without any uncertainty telling. It has to
    /// stay in sight, unless the number that stands out is one that the scale cannot
    /// change, such as a period.
    pub fn left_out(&self) -> Option<&str> {
        if self.drawn_column().is_some() {
            // The tool says it in the words for its own numbers.
            return None;
        }
        let analysis = self.analysis();
        let is_length = self.curve_numbers().is_none_or(|(choice, fit)| {
            let (_, lengths, _) = choice.model.parameters()[main_parameter(fit.model)];
            lengths != 0
        });
        let says = is_length && !analysis.rows.is_empty() && !analysis.not_covered.is_empty();
        says.then_some(analysis.not_covered.as_str())
    }

    /// What the uncertainties of the curve on show stand for, or else those of the
    /// points. Without [`Session::left_out`], which is in sight already.
    pub fn about_uncertainties(&self) -> String {
        let analysis = self.analysis();
        let all = match self.curve_numbers() {
            Some((choice, fit)) => analysis.about_fit(choice, fit),
            None if analysis.rows.is_empty() || self.drawn_column().is_some() => String::new(),
            None => analysis.about_uncertainties(),
        };
        match self.left_out() {
            Some(told) => all.replace(&format!(" {told}"), ""),
            None => all,
        }
    }
}
