//! What every result rests on: the length and the speed of filming that the user gave.
//!
//! A slip in either changes every number, and the points often can't show it. So both
//! are told to everybody in the same words, whatever comes out. To speak up only when
//! something looks wrong would give away what was expected.
//!
//! They are beside the tape, as a row of their own would take room from the graph.

use crate::model::{Session, Step};
use eframe::egui::{Button, RichText, TextWrapMode, Ui};
use tracker_core::calibration::{Calibration, Scale};

/// The known length, once there is a graph that rests on it.
pub fn length(ui: &mut Ui, session: &mut Session) {
    if session.step() != Step::Graph {
        return;
    }
    let told = RichText::new(told_length(&session.project().calibration)).small();
    // A number stays beside its unit.
    let button = Button::new(told).wrap_mode(TextWrapMode::Extend);
    let clicked = ui
        .add_enabled(session.is_settled(), button)
        .on_hover_text("Every length comes from this. Click to change it.")
        .clicked();
    if clicked {
        session.go_to(Step::Length);
    }
}

/// The speed of filming. It is a question until there is a graph that rests on it.
pub fn told_speed(session: &Session) -> String {
    match session.project().filmed_at {
        Some(rate) => format!("Filmed at {rate:.0}/s"),
        None if session.step() == Step::Graph => "Filmed at normal speed".into(),
        None => "Slow motion?".into(),
    }
}

fn told_length(calibration: &Calibration) -> String {
    let unit = calibration.unit();
    match calibration.scale {
        None => "No length given".into(),
        Some(Scale::Line { length, .. }) => format!("Your line is {} {unit}", number(length)),
        Some(Scale::Rectangle { width, height, .. }) => {
            let (width, height) = (number(width), number(height));
            format!("Your rectangle is {width} by {height} {unit}")
        }
    }
}

/// As it was given, but without a long row of zeros.
fn number(value: f64) -> String {
    if (1e-4..1e6).contains(&value) {
        value.to_string()
    } else {
        format!("{value:e}")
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
        assert_eq!(told_length(&given), "No length given");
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
            assert_eq!(told_length(&given), words);
        }
        given.unit = "m".into();
        given.scale = Some(Scale::Rectangle {
            corners: [a, b, a, b],
            width: 0.5,
            height: 2.0,
        });
        assert_eq!(told_length(&given), "Your rectangle is 0.5 by 2 m");
    }
}
