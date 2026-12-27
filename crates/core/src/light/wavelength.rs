//! From distance along a profile to wavelength.

use super::colour::Light;
use super::profile::{Profile, ProfilePoint};
use crate::geom::Measured;
use crate::spectrum::solve::{Solved, solve};
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// What a colour camera cannot tell, however good the wavelength scale.
pub const CAMERA_LIMIT: &str = "A colour camera sees some wavelengths far better than others, and \
    this is not corrected. Do not compare the brightness of different wavelengths. The same \
    wavelength can be compared between pictures taken with the same fixed settings.";

/// A place on a profile whose wavelength is known.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    /// Along the profile. The uncertainty is that of a fitted peak, or of
    /// placing a mark by hand ([`crate::calibration::Calibration::click_error`]).
    pub distance: Measured,
    /// Nanometres.
    pub wavelength: f64,
}

/// The same, if the wavelength is not quite sure either. Two lines of a lamp that the
/// camera sees as one lie somewhere between their wavelengths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnownLine {
    pub place: Measured,
    /// Nanometres.
    pub wavelength: Measured,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum ScaleError {
    #[error("Mark at least two known wavelengths.")]
    TooFewMarks,
    #[error("Every mark needs a place, an uncertainty above zero and a wavelength.")]
    BadMark,
    #[error("Two marks share a place or a wavelength.")]
    Repeated,
    #[error("The wavelengths must rise all the way along the line, or fall all the way.")]
    Disordered,
    #[error("Two marks are too close together to tell apart.")]
    TooClose,
}

/// Wavelength as a straight line or a gentle curve through the marks.
#[derive(Clone, Debug)]
pub struct WavelengthScale {
    solved: Solved,
    /// First and last mark.
    ends: (f64, f64),
    /// How much further the marks miss than their uncertainties explain.
    noise: f64,
    /// How far any line may be off the scale for the same reason, in nanometres: what the
    /// uncertainties of the marks do not explain. Between the marks this is more than the
    /// scale itself would gain from it, so that is not counted a second time.
    unexplained: f64,
    /// Typical distance of the marks from the scale, in nanometres. `None` with
    /// two marks, which any straight line fits.
    pub miss: Option<f64>,
    pub notes: Vec<String>,
}

/// A wavelength read off a scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wavelength {
    /// Nanometres.
    pub value: Measured,
    /// Outside the outer marks. The scale is a guess there, and so is the error
    /// bar.
    pub beyond_marks: bool,
}

impl WavelengthScale {
    /// Two or three marks give a straight line. Four or more give a gentle curve,
    /// because no grating or prism spreads light quite evenly. It is never more
    /// than a quadratic, which one misplaced mark cannot bend without a note.
    pub fn new(marks: &[Mark]) -> Result<Self, ScaleError> {
        let exact = |mark: &Mark| KnownLine {
            place: mark.distance,
            wavelength: Measured::new(mark.wavelength, 0.0),
        };
        let lines: Vec<KnownLine> = marks.iter().map(exact).collect();
        Self::through(&lines, true)
    }

    /// Straight, or with a gentle bend if that is allowed and there are enough lines to
    /// tell: [`Self::LEAST_TO_BEND`].
    pub fn through(lines: &[KnownLine], may_bend: bool) -> Result<Self, ScaleError> {
        let marks = in_order(lines)?;
        let ends = (marks[0].place.value, marks[marks.len() - 1].place.value);
        let bent = || {
            let bent = fit(&marks, ends, 2)?;
            keeps_direction(&bent.amounts).then_some((bent, marks.len() - 3))
        };
        let curve = if may_bend && marks.len() >= Self::LEAST_TO_BEND {
            bent()
        } else {
            None
        };
        let (solved, spare) = match curve {
            Some(curve) => curve,
            None => (
                fit(&marks, ends, 1).ok_or(ScaleError::BadMark)?,
                marks.len() - 2,
            ),
        };
        let noise = if spare > 0 {
            (solved.chi2 / spare as f64).sqrt().max(1.0)
        } else {
            1.0
        };
        let steepness = steepness(&marks);
        let sigmas = marks.iter().map(|mark| sigma(mark, steepness));
        let square = solved.left.iter().zip(sigmas.clone());
        let square = square.map(|(left, sigma)| (left * sigma).powi(2));
        let miss = (square.sum::<f64>() / marks.len() as f64).sqrt();
        let usual = sigmas.map(|sigma| sigma * sigma).sum::<f64>() / marks.len() as f64;
        Ok(Self {
            miss: (spare > 0).then_some(miss),
            notes: notes(marks.len(), misfits(&solved, spare)),
            solved,
            ends,
            noise,
            unexplained: ((noise * noise - 1.0) * usual).sqrt(),
        })
    }

    /// With fewer, a bend would go through all the lines, and nothing would tell a real one
    /// from a slip.
    pub const LEAST_TO_BEND: usize = 4;

    pub fn is_bent(&self) -> bool {
        self.solved.amounts.len() > 2
    }

    /// How far the scale is from a straight one halfway between the outer marks, in
    /// nanometres. `None` if it is straight.
    pub fn bend(&self) -> Option<Measured> {
        let amount = self.solved.amounts.get(2)?;
        Some(Measured::new(
            amount.abs(),
            self.noise * self.solved.sigma(&[(2, 1.0)]),
        ))
    }

    /// Wavelength at a place. The uncertainty joins that of the place with that of
    /// the scale. `None` so far outside the marks that the scale turns back.
    pub fn at(&self, distance: Measured) -> Option<Wavelength> {
        let along = |x: f64| (2.0 * x - self.ends.0 - self.ends.1) / (self.ends.1 - self.ends.0);
        let u = along(distance.value);
        let amounts = &self.solved.amounts;
        let slopes: Vec<(usize, f64)> = (0..amounts.len()).map(|k| (k, u.powi(k as i32))).collect();
        let value = slopes.iter().map(|(k, power)| amounts[*k] * power).sum();
        let bend = amounts.get(2).copied().unwrap_or(0.0);
        let slope = amounts[1] + 2.0 * bend * u;
        if slope * amounts[1] <= 0.0 {
            return None;
        }
        let place = slope * 2.0 / (self.ends.1 - self.ends.0) * distance.sigma;
        let scale = self.solved.sigma(&slopes);
        // Nothing checks the bend out there, so allow for all of it being wrong.
        let guess = bend * (u.abs() - 1.0).max(0.0).powi(2);
        Some(Wavelength {
            value: Measured::new(
                value,
                scale.hypot(place).hypot(guess).hypot(self.unexplained),
            ),
            beyond_marks: !(self.ends.0..=self.ends.1).contains(&distance.value),
        })
    }
}

fn notes(marks: usize, misfits: bool) -> Vec<String> {
    let mut notes = Vec::new();
    if marks == 2 {
        notes.push(
            "Two marks cannot show whether the wavelengths are evenly spread, and the error bars \
             do not cover it. Mark a third and a fourth line."
                .into(),
        );
    }
    if marks == 3 {
        notes.push(
            "Three marks cannot measure how unevenly the wavelengths are spread, and the error \
             bars may not cover it. Mark a fourth line."
                .into(),
        );
    }
    if misfits {
        notes.push(
            "The marks do not agree with the scale. Either the wavelengths are spread very \
             unevenly, as a strong grating or a prism makes them, or a mark is misplaced. The \
             error bars are wider for it, but may still be too small. Check the marks."
                .into(),
        );
    }
    notes
}

fn in_order(lines: &[KnownLine]) -> Result<Vec<KnownLine>, ScaleError> {
    if lines.len() < 2 {
        return Err(ScaleError::TooFewMarks);
    }
    let sound = |line: &KnownLine| {
        let (d, w) = (line.place, line.wavelength);
        let are_numbers = [d.value, d.sigma, w.value, w.sigma]
            .iter()
            .all(|n| n.is_finite());
        are_numbers && d.sigma > 0.0 && w.value > 0.0 && w.sigma >= 0.0
    };
    if !lines.iter().all(sound) {
        return Err(ScaleError::BadMark);
    }
    let mut lines = lines.to_vec();
    lines.sort_by(|a, b| a.place.value.total_cmp(&b.place.value));
    let steps: Vec<(f64, f64)> = lines
        .windows(2)
        .map(|w| {
            let apart = w[1].place.value - w[0].place.value;
            (apart, w[1].wavelength.value - w[0].wavelength.value)
        })
        .collect();
    if steps.iter().any(|(x, l)| *x == 0.0 || *l == 0.0) {
        return Err(ScaleError::Repeated);
    }
    let are_close = |w: &[KnownLine]| {
        let apart = w[1].place.value - w[0].place.value;
        apart < CLEAR_OF * w[0].place.sigma.hypot(w[1].place.sigma)
    };
    if lines.windows(2).any(are_close) {
        return Err(ScaleError::TooClose);
    }
    let rises = steps[0].1 > 0.0;
    if steps.iter().any(|(_, l)| (*l > 0.0) != rises) {
        return Err(ScaleError::Disordered);
    }
    Ok(lines)
}

/// How many times the uncertainty of the distance between them two marks have to be apart.
/// Any closer, the scale could run either way.
const CLEAR_OF: f64 = 3.0;

/// Nanometres for each unit of distance, over all the marks.
fn steepness(marks: &[KnownLine]) -> f64 {
    let (a, b) = (marks[0], marks[marks.len() - 1]);
    ((b.wavelength.value - a.wavelength.value) / (b.place.value - a.place.value)).abs()
}

/// How far a mark may be off a right scale, in nanometres.
fn sigma(mark: &KnownLine, steepness: f64) -> f64 {
    (steepness * mark.place.sigma).hypot(mark.wavelength.sigma)
}

/// Polynomial in the distance, running from -1 to 1 between the outer marks.
fn fit(marks: &[KnownLine], ends: (f64, f64), degree: usize) -> Option<Solved> {
    let steepness = steepness(marks);
    let weight = |i: usize| 1.0 / sigma(&marks[i], steepness);
    let along = |i: usize| (2.0 * marks[i].place.value - ends.0 - ends.1) / (ends.1 - ends.0);
    let values = DVector::from_fn(marks.len(), |i, _| marks[i].wavelength.value * weight(i));
    let powers = |_: &[f64]| {
        DMatrix::from_fn(marks.len(), degree + 1, |i, k| {
            weight(i) * along(i).powi(k as i32)
        })
    };
    solve(&values, powers, Vec::new())
}

/// Whether a curve still rises or falls all the way between the outer marks.
fn keeps_direction(amounts: &[f64]) -> bool {
    amounts[1].abs() > 2.0 * amounts[2].abs()
}

/// Whether the misfit would come about by luck less than once in a hundred
/// (Wilson and Hilferty 1931).
fn misfits(solved: &Solved, spare: usize) -> bool {
    if spare == 0 {
        return false;
    }
    let n = spare as f64;
    let part = 2.0 / (9.0 * n);
    solved.chi2 > n * (1.0 - part + 2.326 * part.sqrt()).powi(3)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpectrumPoint {
    pub wavelength: Wavelength,
    pub light: Light,
    /// As in [`super::ProfilePoint`].
    pub clipped: f64,
}

/// Brightness against wavelength.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LightSpectrum {
    pub points: Vec<SpectrumPoint>,
    /// Things to know before trusting the numbers.
    pub notes: Vec<String>,
}

/// Turn a profile into a spectrum.
pub fn light_spectrum(profile: &Profile, scale: &WavelengthScale) -> LightSpectrum {
    let point = |p: &ProfilePoint| {
        Some(SpectrumPoint {
            wavelength: scale.at(Measured::new(p.distance, 0.0))?,
            light: p.light,
            clipped: p.clipped,
        })
    };
    let points: Vec<SpectrumPoint> = profile.points.iter().filter_map(point).collect();
    let mut notes = vec![CAMERA_LIMIT.to_owned()];
    notes.extend(profile.notes.iter().chain(&scale.notes).cloned());
    if points.iter().any(|p| p.wavelength.beyond_marks) {
        notes.push(
            "Wavelengths beyond the outer marks are a guess. Mark lines nearer the ends.".into(),
        );
    }
    if points.len() < profile.points.len() {
        notes.push(
            "The ends of the line are left out, because the scale does not reach them.".into(),
        );
    }
    LightSpectrum { points, notes }
}
