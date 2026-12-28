//! What to know before trusting a spectrum, in words.

use super::clip::Clip;
use super::search::Search;
use super::{Limits, Peak};
use crate::notation::written;
use nalgebra::DVector;

pub(super) fn notes(clip: &Clip, search: &Search, peaks: &[Peak], limits: Limits) -> Vec<String> {
    let (fastest, finest) = (short(limits.fastest), short(limits.finest));
    let mut notes = Vec::new();
    if clip.skipped > 0 {
        notes.push(format!(
            "Points left out for having no proper value: {}.",
            clip.skipped
        ));
    }
    if peaks.is_empty() {
        notes.push("No frequency stands out from the noise.".into());
    }
    notes.extend(not_searched(clip, peaks, &fastest));
    if search.fitted.model.degree > 1 {
        notes.push(format!(
            "A slow, curved drift was taken out. The clip is too short to say whether it is \
             an oscillation slower than {finest} Hz."
        ));
    }
    notes.extend(misfits(clip, search));
    if !search.unsteady.is_empty() || search.full || hardly_repeats(clip, peaks) {
        notes.push(
            "If the motion starts, stops or changes during the clip, it may be that none of these \
             frequencies is real. Select only the part where it swings."
                .into(),
        );
    }
    notes.extend(peaks.iter().flat_map(|peak| about(clip, peak)));
    if peaks.iter().any(|p| p.decay.is_none()) {
        notes.push(
            "Unless a swing is said to change in size, its amplitude is the average over the clip. \
             If it dies away too slowly to notice, it was larger at the start."
                .into(),
        );
    }
    if peaks.iter().any(|p| !p.could_also_be.is_empty()) {
        notes.push(format!(
            "Some frequencies could be false copies of others. Anything faster than {fastest} Hz, \
             half the frame rate, looks slower than it is or may be missed. Film at a higher frame \
             rate to check."
        ));
    }
    notes
}

/// Frequencies that this clip cannot show.
fn not_searched(clip: &Clip, peaks: &[Peak], fastest: &str) -> Vec<String> {
    let mut notes = Vec::new();
    if peaks.is_empty() || clip.uneven {
        notes.push(format!(
            "A frequency faster than {fastest} Hz, half the frame rate, may be missed. Film at a \
             higher frame rate to look for one."
        ));
    }
    if clip.cut_short {
        notes.push(format!(
            "Frequencies faster than {} Hz were not looked for, because the clip is so long. \
             Select a shorter part.",
            short(clip.hertz(clip.range.1))
        ));
    }
    notes
}

/// Ways in which steady or evenly dying waves do not describe the points.
fn misfits(clip: &Clip, search: &Search) -> Vec<String> {
    let mut notes: Vec<String> = search
        .unsteady
        .iter()
        .map(|turn| {
            format!(
                "The motion near {} Hz is not one steady oscillation. Its strength or frequency \
                 changes in a way that this fit cannot follow, as friction can cause, or there \
                 is another frequency close by, which a longer clip might separate. Its error \
                 bars may be too small.",
                short(clip.hertz(*turn))
            )
        })
        .collect();
    if search.full {
        notes.push(
            "There are more frequencies than are listed, so the error bars may be too small. A \
             motion that repeats but is not a plain sine has many, at multiples of the lowest."
                .into(),
        );
    }
    if notes.is_empty() && looks_smoothed(&search.fitted.solved.left) {
        notes.push(
            "The scatter is not random from one point to the next, so error bars may be too \
             small and weak frequencies may not be real. If these are speeds or accelerations, \
             use the positions instead."
                .into(),
        );
    }
    notes
}

/// A single push or stop can be copied by a few waves that hardly get going.
fn hardly_repeats(clip: &Clip, peaks: &[Peak]) -> bool {
    let cycles = |peak: &Peak| {
        let rate = peak.decay.map_or(0.0, |k| k.value.abs());
        // After two of its lifetimes a swing is down to a seventh.
        peak.frequency.value * clip.length.min(2.0 / rate)
    };
    peaks.first().is_some_and(|p| cycles(p) < 3.0) || peaks.iter().any(|p| cycles(p) < 1.0)
}

fn about(clip: &Clip, peak: &Peak) -> Vec<String> {
    let mut notes = Vec::new();
    let cycles = peak.frequency.value * clip.length;
    let frequency = short(peak.frequency.value);
    if cycles < 2.0 {
        notes.push(format!(
            "Only {} cycles at {frequency} Hz fit in the clip. A longer clip would be \
             more certain.",
            written(&format!("{cycles:.1}"))
        ));
    }
    if peak.decay.is_some() {
        notes.push(format!(
            "The oscillation at {frequency} Hz changes in size during the clip. Its amplitude is \
             given at the start, supposing that it changes by the same share every second."
        ));
    }
    notes
}

/// Whether neighbouring points are wrong in the same direction too often.
fn looks_smoothed(left: &DVector<f64>) -> bool {
    let n = left.len();
    let together: f64 = left
        .iter()
        .zip(left.iter().skip(1))
        .map(|(a, b)| a * b)
        .sum();
    n >= 20 && together > 3.0 / (n as f64).sqrt() * left.norm_squared()
}

/// Three significant figures.
fn short(value: f64) -> String {
    let places = (2.0 - value.abs().max(1e-9).log10().floor()).clamp(0.0, 9.0);
    written(&format!("{value:.*}", places as usize))
}
