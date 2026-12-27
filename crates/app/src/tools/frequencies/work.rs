//! The frequencies of one object, with every ± as wide as the errors of a followed object
//! call for. This can take a minute, so it is done in the background.

use super::model::{MOST_POINTS, Source};
use crate::model::Session;
use std::f64::consts::{PI, TAU};
use tracker_core::analysis::{Analysis, Shift};
use tracker_core::fit::{Datum, Doubt, Model};
use tracker_core::geom::{Measured, small_sample_widening_between};
use tracker_core::kinematics::FOLLOWED_LINK;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::spectrum::{Limits, Peak, Spectrum, Strength, spectrum_while};

/// A wave this many times larger than what errors make of nothing is not taken for one of
/// them. With all frequencies that are tried, chance alone often gets to three.
const CLEAR: f64 = 5.0;

/// All that the answer depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub source: Source,
    data: Vec<Datum>,
    /// How much of the error of one point the next can keep, at most.
    link: f64,
    /// What one standard error of each thing that points share does to each of them, such as
    /// that of the scale. Nothing if that is not known.
    shared: Option<Vec<Vec<f64>>>,
    /// To ask whether a height is that of a pendulum.
    height: Option<Box<Analysis>>,
}

/// One frequency.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub frequency: Measured,
    pub period: Measured,
    pub amplitude: Measured,
    /// Seconds until it has half its size, or below zero until it had.
    pub half_life: Option<Measured>,
    pub could_also_be: Vec<f64>,
    /// How many of them there are in the clip.
    pub cycles: f64,
    /// How many pictures there are of each.
    pub pictures: f64,
    /// Errors in following the object could make one like it.
    pub is_faint: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Strongest first.
    pub waves: Vec<Wave>,
    pub curve: Vec<Strength>,
    pub limits: Limits,
    /// All that the core has to say.
    pub notes: Vec<String>,
    /// Frames without a point lie between the points.
    pub has_gaps: bool,
    /// The height goes up and down twice in each swing.
    pub is_half_a_swing: bool,
    /// Whether neighbouring points can be off together, and ± allows for it.
    pub is_linked: bool,
    /// Whether the ± of an amplitude has the error of the scale in it.
    pub knows_scale: bool,
}

impl Input {
    pub fn of(session: &Session, source: Source) -> Result<Self, String> {
        let analysis = session.analysis();
        let quantity = source.quantity();
        let rows = analysis.rows.iter().enumerate();
        let rows = rows.filter_map(|(k, row)| Some((k, row, quantity.of(&row.state)?)));
        let rows: Vec<_> = rows.collect();
        if rows.len() > MOST_POINTS {
            return Err(format!(
                "There are too many points to look for frequencies in. Drag the ends of the \
                 timeline to use a part with no more than {MOST_POINTS} of them."
            ));
        }
        let data = rows.iter().map(|(_, row, value)| Datum {
            time: row.state.time,
            value: value.value,
            sigma: value.sigma,
        });
        let is_followed = rows.iter().any(|(_, row, _)| row.run.is_some());
        let place = match source {
            Source::X => Some(0),
            Source::Y => Some(1),
            Source::Vx => Some(2),
            Source::Vy => Some(3),
            Source::Ax | Source::Ay => None,
        };
        let of_place = place.and_then(|place| {
            let errors = analysis.shared_errors()?;
            let along =
                |error: &Vec<Shift>| rows.iter().map(|(k, ..)| error[*k].0[place]).collect();
            Some(errors.iter().map(along).collect())
        });
        let scale = analysis.scale_error;
        let of_scale = || {
            let values = rows.iter().map(|(.., value)| value.value * scale);
            vec![values.collect()]
        };
        Ok(Self {
            source,
            data: data.collect(),
            link: if is_followed { FOLLOWED_LINK } else { 0.0 },
            shared: of_place.or_else(|| scale.is_finite().then(of_scale)),
            height: source.is_up().then(|| Box::new(analysis.clone())),
        })
    }

    /// Slow.
    pub fn work(&self, is_wanted: &dyn Fn() -> bool) -> Result<Found, String> {
        let found = spectrum_while(&self.data, is_wanted).map_err(|why| why.to_string())?;
        let (faint, more) = self.faint(&found);
        let waves = found.peaks.iter().zip(faint);
        let waves = waves.map(|(peak, is_faint)| self.wave(&found, peak, more, is_faint));
        Ok(Found {
            waves: waves.collect(),
            has_gaps: self.has_gaps(),
            is_half_a_swing: is_wanted() && self.is_half_a_swing(),
            is_linked: self.link > 0.0,
            knows_scale: self.shared.is_some(),
            curve: found.curve,
            limits: found.limits,
            notes: found.notes,
        })
    }

    /// How many times wider the ± of this wave has to be than the core has it, as errors go
    /// together.
    fn wider(&self, found: &Spectrum, peak: &Peak) -> f64 {
        let turn = PI * peak.frequency.value / found.limits.fastest;
        // Points whose errors go together tell less about how large errors are: 150 of them
        // only as much as 12 with errors of their own.
        let alone = self.data.len() as f64 * (1.0 - self.link) / (1.0 + self.link);
        wider(self.link, turn) * small_sample_widening_between(alone - 1.0)
    }

    /// Which of the waves errors could have made, and how many times wider that makes ± for
    /// all: the core takes them for waves, so what they hold is missing from the scatter that
    /// it judges ± by.
    fn faint(&self, found: &Spectrum) -> (Vec<bool>, f64) {
        let peaks = &found.peaks;
        let squares = peaks.iter().map(|peak| {
            let shape = self.shape(found.start, peak);
            shape.iter().map(|value| value * value).sum::<f64>()
        });
        let squares: Vec<f64> = squares.collect();
        let count = self.data.len() as f64;
        // The scatter of the points, from the wave whose ± nothing else makes wider.
        let scatter = peaks.iter().zip(&squares);
        let scatter = scatter.map(|(peak, square)| peak.amplitude.sigma * square.sqrt());
        let scatter = scatter.fold(f64::INFINITY, f64::min);
        let mut faint = vec![false; peaks.len()];
        let mut more = 1.0;
        // Each that is found to be weak can make another weak, and none strong again.
        for _ in 0..=peaks.len() {
            let mut held = 0.0;
            for ((is_faint, peak), square) in faint.iter_mut().zip(peaks).zip(&squares) {
                let sigma = peak.amplitude.sigma * self.wider(found, peak) * more;
                *is_faint |= peak.amplitude.value < CLEAR * sigma;
                if *is_faint {
                    held += peak.amplitude.value.powi(2) * square / count;
                }
            }
            if scatter > 0.0 {
                more = (1.0 + held / (scatter * scatter)).sqrt();
            }
        }
        (faint, more)
    }

    /// `more` as [`Self::faint`] has it.
    fn wave(&self, found: &Spectrum, peak: &Peak, more: f64, is_faint: bool) -> Wave {
        let Peak {
            frequency,
            amplitude,
            decay,
            ..
        } = peak;
        let hertz = frequency.value;
        let wider = more * self.wider(found, peak);
        let wide = |m: Measured| Measured::new(m.value, m.sigma * wider);
        let frequency = wide(*frequency);
        let alone = wide(*amplitude);
        let shared = self.shared.iter().flatten();
        let shared = shared.map(|error| self.moved(found.start, peak, error).powi(2));
        let shared = shared.sum::<f64>().sqrt();
        let half_life = decay.map(wide).map(|k| {
            let value = std::f64::consts::LN_2 / k.value;
            Measured::new(value, (value / k.value * k.sigma).abs())
        });
        Wave {
            frequency,
            period: Measured::new(1.0 / hertz, frequency.sigma / (hertz * hertz)),
            amplitude: Measured::new(alone.value, alone.sigma.hypot(shared)),
            half_life,
            could_also_be: peak.could_also_be.clone(),
            cycles: hertz / found.limits.finest,
            pictures: 2.0 * found.limits.fastest / hertz,
            is_faint,
        }
    }

    /// How far an amplitude moves if each point does by this much.
    fn moved(&self, start: f64, peak: &Peak, by: &[f64]) -> f64 {
        let shape = self.shape(start, peak);
        let mean = shape.iter().sum::<f64>() / shape.len() as f64;
        // What moves all points alike moves no amplitude.
        let shape: Vec<f64> = shape.into_iter().map(|value| value - mean).collect();
        let square: f64 = shape.iter().map(|value| value * value).sum();
        let along: f64 = shape.iter().zip(by).map(|(a, b)| a * b).sum();
        if square > 0.0 { along / square } else { 0.0 }
    }

    /// The wave at each point, if its amplitude were 1.
    fn shape(&self, start: f64, peak: &Peak) -> Vec<f64> {
        let fade = peak.decay.map_or(0.0, |k| k.value);
        let shape = self.data.iter().map(|datum| {
            let t = datum.time - start;
            (-fade * t).exp() * (TAU * peak.frequency.value * t + peak.phase.value).sin()
        });
        shape.collect()
    }

    fn has_gaps(&self) -> bool {
        let steps = self.data.windows(2).map(|pair| pair[1].time - pair[0].time);
        let mut steps: Vec<f64> = steps.collect();
        steps.sort_by(f64::total_cmp);
        let usual = steps.get(steps.len() / 2);
        usual.is_some_and(|usual| steps.last().is_some_and(|most| *most > 1.5 * usual))
    }

    /// As the program judges a curve through the height.
    fn is_half_a_swing(&self) -> bool {
        let Some(analysis) = &self.height else {
            return false;
        };
        [Model::Sine, Model::DampedSine].into_iter().any(|model| {
            let fit = analysis.fit(FitChoice {
                axis: Axis::Y,
                model,
                between: None,
            });
            fit.is_ok_and(|fit| fit.doubts.contains(&Doubt::TwiceEachSwing))
        })
    }
}

/// How many times more a wave can be out than with separate errors, if each error keeps up to
/// `link` of the one before. `turn` is its angle from one picture to the next.
///
/// Linked errors are slow ones, so there are more of them at low frequencies and fewer at high
/// ones. With a link of `r`, their square is `(1 - r²) / (1 - 2 r cos(turn) + r²)` times what
/// it would be without. That is largest at `r = (1 - sin(turn)) / cos(turn)`.
fn wider(link: f64, turn: f64) -> f64 {
    let (sin, cos) = turn.clamp(0.0, PI).sin_cos();
    if cos <= 0.0 {
        return 1.0;
    }
    let link = link.min((1.0 - sin) / cos);
    ((1.0 - link * link) / (1.0 - 2.0 * link * cos + link * link)).sqrt()
}
