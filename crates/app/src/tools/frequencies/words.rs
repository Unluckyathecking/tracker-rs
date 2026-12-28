//! What the panel says.

use super::model::{Source, reach};
use super::work::{Found, Wave};
use crate::model::{Session, told};
use crate::ui::unbroken;
use tracker_core::analysis::Quantity;
use tracker_core::fit::Model;
use tracker_core::geom::Measured;
use tracker_core::notation::written;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::spectrum::Limits;

pub const WAITS: &str =
    "Another tool is still working in the background. The frequencies come once it has finished.";
pub const LOOKING: &str = "Looking for frequencies… A long clip can take a minute. You can go on \
    working meanwhile.";
const TWICE: &str = "The height of something that swings goes up and down twice in each full \
    swing, there and back. So this frequency is twice that of the swing, and this period is only \
    half of its period. For the swing itself, choose “Position across, x”.";
const IF_IT_SWINGS: &str = "If this is a pendulum, choose “Position across, x”: its height goes \
    up and down twice in each full swing, there and back.";
const NOT_A_PLACE: &str = "The position is the best quantity for this. Speeds and accelerations \
    are smoothed over several pictures, which makes fast vibrations look weaker and ± too small.";
const GAPS: &str = "The points are uneven in time, as some are missing. Nothing is filled in: the \
    waves are fitted at the real times. But gaps can let in false frequencies, which are listed \
    under “Could also be”.";
const BOUNCE: &str = "A bounce is marked among these points, and the waves are fitted through both \
    sides of it. The sudden change there makes frequencies of its own, so ± can be too small. To \
    use one side, drag the ends of the timeline.";
/// What stands above the notes of the core.
pub const NOTES: &str = "Before you trust these";

/// Fewer cycles than this may be no cycles at all.
const FEW_CYCLES: f64 = 3.0;
/// With fewer pictures of each, a fast vibration that looks slow is the first thing to think of.
const FEW_PICTURES: f64 = 4.0;
/// More would hide the rest.
const MOST_RIVALS: usize = 6;

/// Such as `1.50 Hz`.
pub fn hertz(value: f64) -> String {
    let places = (2.0 - value.abs().max(1e-9).log10().floor()).clamp(0.0, 9.0) as usize;
    written(&format!("{value:.places$}\u{a0}Hz"))
}

pub fn frequency(place: usize, wave: &Wave) -> String {
    format!("{}. {}", place + 1, unbroken(&told(wave.frequency, "Hz")))
}

/// The other numbers of a wave, each on a line of its own.
pub fn about(wave: &Wave, unit: &str) -> Vec<String> {
    let number = |value, unit: &str| unbroken(&told(value, unit));
    let mut lines = vec![format!("Period: {}", number(wave.period, "s"))];
    let amplitude = number(wave.amplitude, unit);
    lines.push(match wave.half_life {
        Some(_) => format!("Amplitude at the start: {amplitude}"),
        None => format!("Amplitude: {amplitude}"),
    });
    if let Some(half) = wave.half_life {
        let (word, half) = match half.value < 0.0 {
            true => ("Doubles", Measured::new(-half.value, half.sigma)),
            false => ("Halves", half),
        };
        lines.push(format!("{word} in: {}", number(half, "s")));
    }
    if !wave.could_also_be.is_empty() {
        let mut rivals: Vec<String> = wave.could_also_be.iter().map(|f| hertz(*f)).collect();
        let more = rivals.len().saturating_sub(MOST_RIVALS);
        rivals.truncate(MOST_RIVALS);
        let more = match more {
            0 => String::new(),
            more => format!(" or {more} others"),
        };
        lines.push(format!("Could also be: {}{more}", rivals.join(", ")));
    }
    lines
}

/// What is wrong with one wave, the worst first.
pub fn warnings(wave: &Wave) -> Vec<String> {
    let mut warnings = Vec::new();
    if wave.is_faint {
        warnings.push(
            "Too weak to be sure of: errors in following the object can look like it.".into(),
        );
    }
    if wave.cycles < FEW_CYCLES {
        warnings.push(written(&format!(
            "The clip is short for this: it holds only {:.1} cycles.",
            wave.cycles
        )));
    }
    if wave.pictures < FEW_PICTURES {
        warnings.push(written(&format!(
            "The pictures are far apart in time for this: there are only {:.1} to a cycle. A \
             faster vibration could look just like it.",
            wave.pictures
        )));
    }
    warnings
}

/// What is wrong with all of them, the worst first.
pub fn doubts(session: &Session, source: Source, found: &Found) -> Vec<String> {
    let analysis = session.analysis();
    let mut doubts = Vec::new();
    if found.is_half_a_swing {
        doubts.push(TWICE.into());
    }
    if analysis.rows.windows(2).any(|w| w[0].part != w[1].part) {
        doubts.push(BOUNCE.into());
    }
    if !source.is_position() {
        doubts.push(NOT_A_PLACE.into());
    }
    let of_points = analysis.doubts.iter().filter(|doubt| doubt.is_warning());
    doubts.extend(of_points.map(ToString::to_string));
    doubts.extend(analysis.speed_doubt.map(str::to_owned));
    let unchecked = analysis.unchecked(FitChoice {
        // Places are to check whichever way they are read.
        axis: if source.is_up() { Axis::Y } else { Axis::X },
        model: Model::Line,
        between: None,
    });
    doubts.extend(unchecked.map(|text| text.replace("The curve uses", "This uses")));
    if found.has_gaps {
        doubts.push(GAPS.into());
    }
    doubts
}

/// Everything else to know: first what the core says of these numbers, then of the points.
pub fn notes(session: &Session, source: Source, found: &Found) -> Vec<String> {
    let mut notes = Vec::new();
    let sways = reach(session, Quantity::X) > reach(session, Quantity::Y);
    if source.is_up() && sways && !found.is_half_a_swing {
        notes.push(IF_IT_SWINGS.into());
    }
    notes.extend(found.notes.iter().cloned());
    let zero = session.measured_from();
    let of_points = session.analysis().notes.iter();
    notes.extend(
        of_points
            .filter(|note| zero != Some(note.as_str()))
            .cloned(),
    );
    notes
}

pub fn about_strength(limits: &Limits) -> String {
    format!(
        "Strength is the amplitude of the one wave that fits best at each frequency. Beside each \
         tall peak there are small ones, which come from the length of the clip and not from the \
         motion. This clip shows frequencies from {} to {}, and tells two apart if they differ by \
         {} or more.",
        hertz(limits.finest),
        hertz(limits.fastest),
        hertz(limits.finest),
    )
}

pub fn about_uncertainty(session: &Session, found: &Found) -> String {
    let linked = match found.is_linked {
        true => {
            "the scatter of the points, and for neighbouring points that are off together, as \
             those of a followed object are"
        }
        false => "the scatter of the points",
    };
    let analysis = session.analysis();
    let scale = match (analysis.scale_error > 0.0, found.knows_scale) {
        (true, true) => " That of an amplitude also has the error of placing the scale.",
        (true, false) => " That of an amplitude leaves out the error of placing the scale.",
        (false, _) => "",
    };
    let covered = match analysis.not_covered.as_str() {
        "" => String::new(),
        text => format!(" For amplitudes: {text}"),
    };
    format!(
        "± is a 95 % range. It allows for {linked}.{scale}{covered} It supposes waves that are \
         steady, or that die away evenly. It leaves out any error in the times and in the filming \
         speed, and other frequencies that the clip could not separate from this one."
    )
}
