//! From distance along a profile to wavelength.

use super::colour::Light;
use super::profile::{Profile, ProfilePoint};
use crate::geom::Measured;
use crate::spectrum::solve::{Solved, solve};
use nalgebra::{DMatrix, DVector, SMatrix, SVector};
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
    /// First and last mark.
    ends: (f64, f64),
    /// Of the powers of the distance, which runs from -1 to 1 between the outer marks.
    amounts: Vec<f64>,
    how_sure: HowSure,
    /// Typical distance of the marks from the scale, in nanometres. `None` with
    /// two marks, which any straight line fits.
    pub miss: Option<f64>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
enum HowSure {
    /// Two marks: only how well they were placed is known, and not whether the scale is even.
    Marks(Solved),
    /// What the scale may really be, given the marks.
    Shape(Box<Shape>),
}

/// A wavelength read off a scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wavelength {
    /// Nanometres.
    pub value: Measured,
    /// Outside the outer marks. The scale is a guess there, and so is the error
    /// bar.
    pub beyond_marks: bool,
    /// Whether the uncertainty is worth showing. It is not beyond the marks, nor with only
    /// two of them, where nothing tells how uneven the scale is.
    pub is_judged: bool,
}

impl WavelengthScale {
    /// Two or three marks give a straight line. Four or more give a gentle curve,
    /// because no grating or prism spreads light quite evenly. It is never more
    /// than a quadratic with the little that goes with it, which one misplaced mark cannot
    /// bend without a note.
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
        let count = marks.len();
        let straight = fit(&marks, ends, 1).ok_or(ScaleError::BadMark)?;
        if count == 2 {
            return Ok(Self {
                ends,
                amounts: straight.amounts.to_vec(),
                how_sure: HowSure::Marks(straight),
                miss: None,
                notes: notes(count, false),
            });
        }
        let shape = Shape::through(&marks, ends).ok_or(ScaleError::BadMark)?;
        let bent = (may_bend && count >= Self::LEAST_TO_BEND && shape.keeps_direction())
            .then(|| fit(&marks, ends, 2))
            .flatten();
        let (amounts, misfits) = match bent {
            Some(bent) => (shape.amounts.as_slice().to_vec(), misfits(&bent, count - 3)),
            None => (straight.amounts.to_vec(), misfits(&straight, count - 2)),
        };
        let off = |mark: &KnownLine| {
            let there = value(&amounts, along(ends, mark.place.value));
            (mark.wavelength.value - there).powi(2)
        };
        let miss = (marks.iter().map(off).sum::<f64>() / count as f64).sqrt();
        Ok(Self {
            ends,
            amounts,
            how_sure: HowSure::Shape(Box::new(shape)),
            miss: Some(miss),
            notes: notes(count, misfits),
        })
    }

    /// With fewer, a bend would go through all the lines, and nothing would tell a real one
    /// from a slip.
    pub const LEAST_TO_BEND: usize = 4;

    pub fn is_bent(&self) -> bool {
        self.amounts.len() > 2
    }

    /// How far the scale is from a straight one halfway between the outer marks, in
    /// nanometres. `None` if it is straight.
    pub fn bend(&self) -> Option<Measured> {
        let HowSure::Shape(shape) = &self.how_sure else {
            return None;
        };
        // The even powers are what the middle has and the ends have not cancelled.
        let middle = Powers::from_fn(|k, _| if k > 0 && k % 2 == 0 { 1.0 } else { 0.0 });
        self.is_bent().then(|| {
            Measured::new(
                shape.amounts.dot(&middle).abs(),
                shape.variance(&middle).sqrt(),
            )
        })
    }

    /// Wavelength at a place. The uncertainty joins that of the place with that of
    /// the scale. `None` so far outside the marks that the scale turns back.
    pub fn at(&self, distance: Measured) -> Option<Wavelength> {
        let u = along(self.ends, distance.value);
        let each = 2.0 / (self.ends.1 - self.ends.0);
        let there = value(&self.amounts, u);
        let is_beyond = !(self.ends.0..=self.ends.1).contains(&distance.value);
        // On the way out from the nearer end it must not have turned back.
        let end = u.clamp(-1.0, 1.0);
        let way = slope(&self.amounts, end);
        let turns = |k: u32| slope(&self.amounts, end + (u - end) * f64::from(k) / 8.0);
        if (0..=8).any(|k| turns(k) * way <= 0.0) {
            return None;
        }
        let sigma = match &self.how_sure {
            HowSure::Marks(solved) => {
                let scale = solved.sigma(&[(0, 1.0), (1, u)]);
                scale.hypot(way * each * distance.sigma)
            }
            HowSure::Shape(shape) => {
                let powers = Shape::powers(u);
                // A straight scale is off by all that the shape bends.
                let off = there - shape.amounts.dot(&powers);
                let place = slope(shape.amounts.as_slice(), u) * each * distance.sigma;
                (shape.variance(&powers) + off * off + shape.scatter.powi(2) + place * place).sqrt()
            }
        };
        Some(Wavelength {
            value: Measured::new(there, sigma),
            beyond_marks: is_beyond,
            is_judged: !is_beyond && matches!(self.how_sure, HowSure::Shape(_)),
        })
    }
}

fn along(ends: (f64, f64), place: f64) -> f64 {
    (2.0 * place - ends.0 - ends.1) / (ends.1 - ends.0)
}

fn value(amounts: &[f64], u: f64) -> f64 {
    amounts.iter().rev().fold(0.0, |sum, a| sum * u + a)
}

/// Of the value, for each unit of `u`.
fn slope(amounts: &[f64], u: f64) -> f64 {
    let each = amounts.iter().enumerate().skip(1);
    each.map(|(k, a)| a * k as f64 * u.powi(k as i32 - 1)).sum()
}

const POWERS: usize = 6;
type Powers = SVector<f64, POWERS>;

/// How the wavelength really runs along the line, as far as the marks tell, and what they
/// leave open.
///
/// No grating or prism spreads light evenly, and none bends the scale as a square alone. Few
/// marks can tell the higher powers, but their size goes with that of the square. Let the
/// marks span `r` of their middle wavelength to either side. Worked out for gratings of 300 to
/// 1000 lines a millimetre with a flat picture, the third, fourth and fifth power are up to
/// 1.4 r, 0.4 r² and 0.4 r³ times the square. For a prism, whose index goes as
/// 1 / wavelength² (Cauchy), they are 1.6 r, 2.7 r² and 4.6 r³ times it, and the square itself
/// is far larger. About that much is allowed for as a standard deviation.
#[derive(Clone, Debug)]
struct Shape {
    amounts: Powers,
    covariance: SMatrix<f64, POWERS, POWERS>,
    /// What has to be added to the error of every mark, in nanometres, for them to agree.
    scatter: f64,
    /// Sum of squares left, each in units of its error.
    chi2: f64,
}

impl Shape {
    /// The third power and those above, for a grating and for a prism.
    const HIGHER: [(f64, f64); 3] = [(1.0, 1.6), (0.4, 2.7), (0.4, 4.6)];
    /// The least square to go by, in the span times `r`. A grating seen from the one side
    /// where its square vanishes still has a third power.
    const LEAST: f64 = 0.05;
    /// The square of a prism, in the same.
    const MOST: f64 = 1.5;

    fn powers(u: f64) -> Powers {
        Powers::from_fn(|k, _| u.powi(k as i32))
    }

    fn variance(&self, of: &Powers) -> f64 {
        (self.covariance * of).dot(of).max(0.0)
    }

    fn through(marks: &[KnownLine], ends: (f64, f64)) -> Option<Self> {
        let (first, last) = (marks[0].wavelength.value, marks[marks.len() - 1].wavelength);
        let half = (last.value - first).abs() / 2.0;
        let r = half / ((last.value + first) / 2.0);
        let even = steepness(marks);
        let mut steep = vec![even; marks.len()];
        let mut square = Self::MOST * r * half;
        let mut shape = None;
        let mut limits = [0.0; 3];
        // The size of the higher powers and the error of each mark in nanometres follow
        // from the shape, which hardly changes after the second turn.
        for _ in 0..3 {
            let prism = square / (Self::MOST * r * half);
            limits = std::array::from_fn(|k| {
                let (of_grating, of_prism) = Self::HIGHER[k];
                let higher = of_grating + (of_prism - of_grating) * prism;
                higher * r.powi(k as i32 + 1) * square
            });
            let now = Self::fit(marks, ends, &steep, limits, 0.0)?;
            let seen = now.amounts[2].powi(2) + now.covariance[(2, 2)];
            square = seen.sqrt().hypot(Self::LEAST * r * half);
            square = square.min(Self::MOST * r * half);
            for (steep, mark) in steep.iter_mut().zip(marks) {
                let u = along(ends, mark.place.value);
                let there = slope(now.amounts.as_slice(), u) * 2.0 / (ends.1 - ends.0);
                *steep = there.abs().max(0.2 * even);
            }
            shape = Some(now);
        }
        let shape = shape?;
        let spare = marks.len() as f64 - 3.0;
        if spare < 1.0 || shape.chi2 <= spare {
            return Some(shape);
        }
        // Chi squared falls as the scatter grows (Mandel and Paule 1982).
        let (mut low, mut high) = (0.0, 2.0 * half);
        for _ in 0..50 {
            let middle = (low + high) / 2.0;
            if Self::fit(marks, ends, &steep, limits, middle)?.chi2 > spare {
                low = middle;
            } else {
                high = middle;
            }
        }
        Self::fit(marks, ends, &steep, limits, high)
    }

    fn fit(
        marks: &[KnownLine],
        ends: (f64, f64),
        steep: &[f64],
        limits: [f64; 3],
        scatter: f64,
    ) -> Option<Self> {
        let penalty = Powers::from_fn(|k, _| match k.checked_sub(3) {
            None => 0.0,
            Some(k) => limits[k].powi(-2),
        });
        let mut known = SMatrix::<f64, POWERS, POWERS>::from_diagonal(&penalty);
        let mut told = Powers::zeros();
        let each: Vec<(Powers, f64, f64)> = marks
            .iter()
            .zip(steep)
            .map(|(mark, steep)| {
                let weight = 1.0 / (sigma(mark, *steep).powi(2) + scatter * scatter);
                let powers = Self::powers(along(ends, mark.place.value));
                (powers, mark.wavelength.value, weight)
            })
            .collect();
        for (powers, value, weight) in &each {
            known += powers * powers.transpose() * *weight;
            told += powers * (value * weight);
        }
        let covariance = known.cholesky()?.inverse();
        let amounts = covariance * told;
        let left = each.iter().map(|(powers, value, weight)| {
            let left = value - amounts.dot(powers);
            left * left * weight
        });
        let chi2 = left.sum::<f64>() + penalty.dot(&amounts.component_mul(&amounts));
        let is_sound = chi2.is_finite() && amounts.iter().all(|a| a.is_finite());
        is_sound.then_some(Self {
            amounts,
            covariance,
            scatter,
            chi2,
        })
    }

    /// Whether it still rises or falls all the way between the outer marks.
    fn keeps_direction(&self) -> bool {
        let slope = |k: i32| slope(self.amounts.as_slice(), f64::from(k) / 16.0);
        (-16..=16).all(|k| slope(k) * slope(0) > 0.0)
    }
}

fn notes(marks: usize, misfits: bool) -> Vec<String> {
    let mut notes = Vec::new();
    if marks == 2 {
        notes.push(
            "Two marks cannot show whether the wavelengths are evenly spread, so the uncertainty is \
             not known. Mark a third and a fourth line."
                .into(),
        );
    }
    if marks == 3 {
        notes.push(
            "Three marks hardly show how unevenly the wavelengths are spread, so the error bars \
             are wide. Mark a fourth line."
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
    let along = |i: usize| along(ends, marks[i].place.value);
    let values = DVector::from_fn(marks.len(), |i, _| marks[i].wavelength.value * weight(i));
    let powers = |_: &[f64]| {
        DMatrix::from_fn(marks.len(), degree + 1, |i, k| {
            weight(i) * along(i).powi(k as i32)
        })
    };
    solve(&values, powers, Vec::new())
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
