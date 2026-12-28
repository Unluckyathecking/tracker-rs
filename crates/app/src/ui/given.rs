//! What every result rests on: the length and the speed of filming that the user gave.
//!
//! A slip in either changes every number, and the points often can't show it. So both
//! are told to everybody in the same words, whatever comes out. To speak up only when
//! something looks wrong would give away what was expected.
//!
//! They are beside the tape, as a row of their own would take room from the graph.

use crate::model::{Session, Step};
use eframe::egui::{Button, Color32, Response, RichText, TextStyle, TextWrapMode, Ui};
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::notation::written;

/// Something that the user gave. Its name for screen readers is always in full.
pub struct Told {
    full: String,
    short: String,
    hint: &'static str,
}

impl Told {
    pub fn button(&self, is_short: bool) -> Button<'static> {
        let face = if is_short { &self.short } else { &self.full };
        // A number stays beside its unit.
        Button::new(RichText::new(face).small()).wrap_mode(TextWrapMode::Extend)
    }

    pub fn explain(&self, button: Response, is_short: bool) -> Response {
        let hint = if is_short {
            format!("{}. {}", self.full, self.hint)
        } else {
            self.hint.into()
        };
        button.accessible_name(&self.full).on_hover_text(hint)
    }
}

/// Whether the full words would leave less than `rest` beside them.
pub fn is_tight(ui: &Ui, all: &[&Told], rest: f32) -> bool {
    let font = TextStyle::Small.resolve(ui.style());
    let spacing = ui.spacing();
    let width = |told: &&Told| {
        let text =
            ui.painter()
                .layout_no_wrap(told.full.clone(), font.clone(), Color32::PLACEHOLDER);
        text.size().x + 2.0 * spacing.button_padding.x + spacing.item_spacing.x
    };
    all.iter().map(width).sum::<f32>() + rest > ui.available_width()
}

/// The known length, once there is a graph that rests on it.
pub fn length(session: &Session) -> Option<Told> {
    let is_used = session.step() == Step::Graph;
    is_used.then(|| told_length(&session.project().calibration))
}

pub fn show_length(ui: &mut Ui, session: &mut Session, told: &Told, is_short: bool) {
    let button = ui.add_enabled(session.is_settled(), told.button(is_short));
    if told.explain(button, is_short).clicked() {
        session.go_to(Step::Length);
    }
}

/// The speed of filming. It is a question until there is a graph that rests on it.
pub fn speed(session: &Session) -> Told {
    told_speed(session.project().filmed_at, session.step() == Step::Graph)
}

fn told_speed(filmed_at: Option<f64>, is_used: bool) -> Told {
    let (full, short) = match filmed_at {
        Some(rate) => {
            let rate = number(rate);
            (format!("Filmed at {rate}/s"), format!("{rate}/s"))
        }
        None if is_used => ("Filmed at normal speed".into(), "Normal speed".into()),
        None => ("Slow motion?".into(), "Slow motion?".into()),
    };
    let hint = if filmed_at.is_some() {
        "Every time comes from this. Click to change it."
    } else {
        "Taken as normal speed unless you say otherwise. Click to change it."
    };
    Told { full, short, hint }
}

fn told_length(calibration: &Calibration) -> Told {
    let unit = calibration.unit();
    let (full, short) = match calibration.scale {
        None => ("No length given".into(), "No length".into()),
        Some(Scale::Line { length, .. }) => {
            let length = format!("{} {unit}", number(length));
            (format!("Your line is {length}"), length)
        }
        Some(Scale::Rectangle { width, height, .. }) => {
            let size = format!("{} by {} {unit}", number(width), number(height));
            (format!("Your rectangle is {size}"), size)
        }
    };
    let hint = "Every length comes from this. Click to change it.";
    Told { full, short, hint }
}

/// As it was given, but without a long row of zeros.
pub fn number(value: f64) -> String {
    if (1e-4..1e6).contains(&value) {
        written(&value.to_string())
    } else {
        written(&format!("{value:e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing;
    use tracker_core::geom::Point;

    #[test]
    fn a_length_is_told_as_it_was_given() {
        let mut given = testing::project().calibration;
        assert_eq!(told_length(&given).full, "No length given");
        let (a, b) = (Point::new(0.0, 0.0), Point::new(0.0, 100.0));
        for (length, unit, words) in [
            (1.0, "m", "Your line is 1 m"),
            (100.0, "m", "Your line is 100 m"),
            (0.082, "m", "Your line is 0.082 m"),
            (30.0, "cm", "Your line is 30 cm"),
            (1e18, "m", "Your line is 1e18 m"),
        ] {
            given.scale = Some(Scale::Line { a, b, length });
            given.unit = unit.into();
            let told = told_length(&given);
            assert_eq!(told.full, words);
            assert_eq!(format!("Your line is {}", told.short), words);
        }
        given.unit = "m".into();
        given.scale = Some(Scale::Rectangle {
            corners: [a, b, a, b],
            width: 0.5,
            height: 2.0,
        });
        let told = told_length(&given);
        assert_eq!(told.full, "Your rectangle is 0.5 by 2 m");
        assert_eq!(told.short, "0.5 by 2 m");
    }

    #[test]
    fn a_speed_is_told_as_it_is_used() {
        for (rate, full, short) in [
            (240.0, "Filmed at 240/s", "240/s"),
            (29.97, "Filmed at 29.97/s", "29.97/s"),
            (1.5, "Filmed at 1.5/s", "1.5/s"),
        ] {
            let told = told_speed(Some(rate), true);
            assert_eq!((told.full.as_str(), told.short.as_str()), (full, short));
        }
    }

    #[test]
    fn a_speed_that_nobody_gave_is_said_to_be_taken_for_granted() {
        for (is_used, full) in [(false, "Slow motion?"), (true, "Filmed at normal speed")] {
            let told = told_speed(None, is_used);
            assert_eq!(told.full, full);
            assert!(told.hint.contains("unless you say otherwise"));
        }
    }
}
