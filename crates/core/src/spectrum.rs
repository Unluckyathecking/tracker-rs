//! The frequencies in a measured quantity.
//!
//! Sines are fitted by least squares at the real times of the points, so frames
//! may be missing or unevenly spaced and nothing is resampled. A steady slope is
//! fitted along with them: taking it out first would eat into a slow swing.
//!
//! Error bars assume that the points are wrong independently of each other. That
//! suits positions. Speeds and accelerations are smoothed over several frames,
//! which also weakens fast frequencies, so prefer the position they came from.

mod clip;
mod frames;
mod notes;
mod search;
pub(crate) mod solve;

use crate::fit::Datum;
use crate::geom::{Measured, small_sample_widening};
use clip::{CYCLE, Clip, Fitted, Model};
use nalgebra::DVector;
use notes::notes;
use search::{UNLIKELY, search, summits};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use thiserror::Error;

pub const MIN_POINTS: usize = 8;
/// More frequencies than this are not looked for.
pub const MOST_PEAKS: usize = 8;

/// One frequency in the motion: `A exp(-k t) sin(2 pi f t + p)`, with `t` from
/// [`Spectrum::start`], as in [`crate::fit`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peak {
    /// Cycles a second.
    pub frequency: Measured,
    /// Half the full swing, in the quantity's own unit. With a `decay`, this is at
    /// the start. Without one it is the average over the clip, because a swing can
    /// die away too slowly to notice.
    pub amplitude: Measured,
    /// Radians, from 0 to one turn.
    pub phase: Measured,
    /// `k`, per second, if the swing dies away. Negative if it grows.
    pub decay: Option<Measured>,
    /// Other frequencies that would fit the points about as well, such as the
    /// nearest two that the frame rate cannot tell from this one.
    pub could_also_be: Vec<f64>,
}

/// Amplitude of the best single sine at one frequency, for drawing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strength {
    pub frequency: f64,
    pub amplitude: f64,
}

/// What the clip can show, in cycles a second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// One cycle in the whole clip. Nothing slower can be seen, and frequencies
    /// closer than this cannot be told apart.
    pub finest: f64,
    /// Half the frame rate. Anything faster shows up as a false, slower copy.
    pub fastest: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spectrum {
    /// Time of the first point.
    pub start: f64,
    /// Strongest first. Empty if nothing stands out from the noise.
    pub peaks: Vec<Peak>,
    pub curve: Vec<Strength>,
    pub limits: Limits,
    /// Things to know before trusting the numbers.
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum SpectrumError {
    #[error("Finding frequencies needs at least {} points.", MIN_POINTS)]
    TooFewPoints,
    #[error("All the points have the same time.")]
    NoTime,
    #[error("The points do not allow a fit. Track more frames.")]
    Undetermined,
    #[error("The search for frequencies was stopped.")]
    Stopped,
}

/// Find the frequencies in a quantity measured over time. The stated
/// uncertainties set the weight of each point; the noise level itself comes from
/// the scatter that the sines leave.
pub fn spectrum(data: &[Datum]) -> Result<Spectrum, SpectrumError> {
    spectrum_while(data, &|| true)
}

/// The same, given up with [`SpectrumError::Stopped`] soon after `is_wanted` says no. With
/// thousands of points the search can take a minute.
pub fn spectrum_while(
    data: &[Datum],
    is_wanted: &dyn Fn() -> bool,
) -> Result<Spectrum, SpectrumError> {
    let clip = Clip::new(data)?;
    let flat = Model {
        degree: 1,
        waves: Vec::new(),
    };
    let flat = clip.fit(&flat).ok_or(SpectrumError::Undetermined)?;
    let curve = clip
        .scan(&flat.solved.left, flat.model.degree)
        .iter()
        .map(|level| Strength {
            frequency: clip.hertz(level.turn),
            amplitude: level.amplitude,
        })
        .collect();
    let search = search(&clip, flat, is_wanted).ok_or(SpectrumError::Stopped)?;
    let limits = Limits {
        finest: 1.0 / clip.length,
        fastest: clip.hertz(clip.frame_turn) / 2.0,
    };
    let peaks = peaks(&clip, &search.fitted);
    let notes = notes(&clip, &search, &peaks, limits);
    Ok(Spectrum {
        start: clip.start,
        peaks,
        curve,
        limits,
        notes,
    })
}

fn peaks(clip: &Clip, fitted: &Fitted) -> Vec<Peak> {
    let mut found: Vec<(f64, Peak)> = (0..fitted.model.waves.len())
        .map(|k| {
            let part = clip.part(fitted, k);
            let mut peak = peak(clip, fitted, k);
            peak.could_also_be = rivals(clip, fitted, k, &part);
            (part.norm_squared(), peak)
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|(_, peak)| peak).collect()
}

/// Frequency, amplitude and phase, with uncertainties from the joint fit.
fn peak(clip: &Clip, fitted: &Fitted, k: usize) -> Peak {
    let (wave, solved) = (fitted.model.waves[k], &fitted.solved);
    let (cos, turn) = fitted.model.places(k);
    let sin = cos + 1;
    let noise = fitted.scatter().sqrt() * small_sample_widening(fitted.freedom);
    let measured =
        |value: f64, slopes: &[(usize, f64)]| Measured::new(value, noise * solved.sigma(slopes));
    let (a, b) = (solved.amounts[cos], solved.amounts[sin]);
    let size = a.hypot(b);
    // The fit counts time from the middle of the clip, half a clip after the start.
    let growth = wave.fade.unwrap_or(0.0).exp();
    let mut slopes = vec![(cos, growth * a / size), (sin, growth * b / size)];
    if wave.fade.is_some() {
        slopes.push((turn + 1, growth * size));
    }
    let half = clip.length / 2.0;
    let square = size * size;
    Peak {
        frequency: measured(clip.hertz(wave.turn), &[(turn, clip.hertz(1.0))]),
        amplitude: measured(growth * size, &slopes),
        phase: measured(
            (a.atan2(b) - wave.turn).rem_euclid(TAU),
            &[(cos, b / square), (sin, -a / square), (turn, -1.0)],
        ),
        decay: wave
            .fade
            .map(|fade| measured(fade / half, &[(turn + 1, 1.0 / half)])),
        could_also_be: Vec::new(),
    }
}

/// Frequencies that would do about as well as wave `k`: copies made by the frame
/// rate, and others that gaps in the clip let in.
fn rivals(clip: &Clip, fitted: &Fitted, k: usize, part: &DVector<f64>) -> Vec<f64> {
    let own = fitted.model.waves[k].turn;
    let degree = fitted.model.degree;
    let left = &fitted.solved.left + part;
    let Some(best) = clip.near(&left, degree, own) else {
        return Vec::new();
    };
    let enough = best.gain - UNLIKELY * fitted.scatter();
    let copies = clip.copies(own);
    let mut turns: Vec<f64> = summits(&clip.scan(&left, degree))
        .into_iter()
        .filter(|l| l.gain > enough && (l.turn - own).abs() > CYCLE)
        .map(|l| l.turn)
        // A copy in range is dealt with below.
        .filter(|turn| copies.iter().all(|c| (c - turn).abs() > CYCLE))
        .collect();
    turns.extend(copies.iter().filter(|copy| {
        let near = clip.near(&left, degree, **copy);
        !clip.uneven || near.is_some_and(|l| l.gain > enough)
    }));
    turns.sort_by(f64::total_cmp);
    turns.into_iter().map(|turn| clip.hertz(turn)).collect()
}
