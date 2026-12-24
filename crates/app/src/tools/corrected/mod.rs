//! What the tools share that undo a tilted camera and a bent lens. What they set belongs to
//! the scale of the project, so none of them saves anything of its own.

mod preview;

pub use preview::Preview;

use crate::ui::theme::palette;
use eframe::egui::{RichText, Ui};

/// Why something cannot be done, so that it stands out.
pub fn warn(ui: &mut Ui, why: &str) {
    let ink = palette(ui).on_alert;
    ui.label(RichText::new(why).color(ink));
}

/// `1.2 %`, without a precision that no estimate has.
pub fn percent(share: f64) -> String {
    let percent = 100.0 * share;
    match percent {
        p if !p.is_finite() || p >= 100.0 => "more than 100 %".into(),
        p if p >= 10.0 => format!("{p:.0} %"),
        p if p >= 0.1 => format!("{p:.1} %"),
        _ => "less than 0.1 %".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn a_share_is_told_as_well_as_it_is_known() {
        for (share, told) in [
            (0.0123, "1.2 %"),
            (0.25, "25 %"),
            (0.0001, "less than 0.1 %"),
            (3.0, "more than 100 %"),
            (f64::INFINITY, "more than 100 %"),
            (f64::NAN, "more than 100 %"),
        ] {
            assert_eq!(percent(share), told);
        }
    }
}
