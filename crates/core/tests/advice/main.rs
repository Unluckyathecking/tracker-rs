//! Advice on made-up clips: quiet when all is well, and right when it is not.

mod clips;
mod later;
mod mistakes;
mod quiet;
mod tracked;

use std::collections::BTreeMap;
use tracker_core::advice::{Fix, Note, advise};
use tracker_core::calibration::Scale;
use tracker_core::project::Project;

/// Made-up clips of each kind.
const CLIPS: usize = 100;

/// Limits were set on other clips than these.
const SEED: u64 = 40;

/// Words beside the numbers that a note may give.
const MEASURED: [&str; 4] = [" wide.", "at frame ", "after frame ", "too few"];

fn notes(project: &Project) -> Vec<Note> {
    let object = &project.objects[0];
    let found = advise(project, object, &project.analyse(object).unwrap());
    for note in &found {
        gives_nothing_away(note);
    }
    found
}

/// A note may say what to check, but never what should come out.
fn gives_nothing_away(note: &Note) {
    let text = &note.text;
    let answers = [
        "free fall",
        "gravity",
        "should",
        "too long",
        "too short",
        "too low",
        "too high",
        "°",
    ];
    for answer in answers {
        assert!(!text.contains(answer), "{answer:?} in {text:?}");
    }
    // Any number would have to be one that was measured and not worked out from an answer.
    let measured = MEASURED.iter().any(|words| text.contains(words));
    let number = text.contains(|c: char| c.is_ascii_digit());
    assert!(!number || measured, "a number in {text:?}");
    // Nor which curve to try, though it may name one that has too few points.
    let curves = ["line", "parabola", "sine", "exponential"];
    let named = curves.iter().any(|curve| text.contains(curve));
    assert!(!named || text.contains("too few"), "{text:?}");
}

fn kind(fix: Fix) -> &'static str {
    match fix {
        Fix::CheckScale => "check scale",
        Fix::CheckFilmedAt => "check filmed at",
        Fix::CheckAxes => "check axes",
        Fix::Look => "look",
        Fix::Click(_) => "click",
        Fix::EndAt(_) => "end at",
        Fix::FitAll => "fit all",
        Fix::FilmAgain => "film again",
    }
}

/// With the length of the scale multiplied.
fn rescaled(project: &Project, by: f64) -> Project {
    let mut project = project.clone();
    if let Some(Scale::Line { length, .. }) = &mut project.calibration.scale {
        *length *= by;
    }
    project
}

/// How often each kind of note was given, as text.
fn told(counts: &BTreeMap<&str, usize>) -> String {
    let parts: Vec<String> = counts.iter().map(|(k, n)| format!("{k} {n}")).collect();
    if parts.is_empty() {
        "none".into()
    } else {
        parts.join(", ")
    }
}
