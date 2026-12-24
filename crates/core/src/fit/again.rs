//! The same curve once its points have moved a little.

use super::equations::Meeting;
use super::solve::refine;
use super::{Datum, Model, from_first, origin, reference, telling, tidy};
use crate::geom::Measured;
use nalgebra::DVector;

/// A curve that was found, as the solver knows it.
pub(crate) struct Curve {
    pub model: Model,
    /// Where the fit's `t` counts from, and where the solver's does.
    pub start: f64,
    pub first: f64,
    pub best: DVector<f64>,
}

impl Curve {
    /// The parameters of the curve through the same points in slightly other places, in
    /// the order of [`Model::parameters`].
    ///
    /// The best curve has then moved a little too, so look for it from here. To search for
    /// a period afresh takes the square of the number of points.
    pub fn moved_to(&self, runs: &[Vec<Datum>]) -> Option<Vec<f64>> {
        let all = from_first(runs, self.first);
        let runs = telling(&all, reference(&all));
        let best = refine(self.model, &runs, self.best.clone());
        let chi2 = Meeting::new(self.model, &runs, &best).chi2();
        let (best, _) = origin::moved(self.model, &best, self.first - self.start);
        let mut parameters: Vec<Measured> =
            best.iter().map(|value| Measured::new(*value, 0.0)).collect();
        tidy(self.model, &mut parameters);
        let values: Vec<f64> = parameters.iter().map(|m| m.value).collect();
        (chi2.is_finite() && values.iter().all(|value| value.is_finite())).then_some(values)
    }
}
