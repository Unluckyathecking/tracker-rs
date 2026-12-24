//! What to know before trusting the results. The first always stays in sight.

use super::theme::{is_short, palette};
use super::widgets::fits;
use crate::model::Remark;
use eframe::egui::{Color32, Label, Response, RichText, TextStyle, Ui};

/// The most serious remark, or its beginning, and how many more there are.
#[derive(Clone)]
pub struct Headline {
    text: String,
    is_warning: bool,
    /// Whether some of the remark was left out.
    pub is_cut: bool,
}

impl Headline {
    /// `open` is whether the others show anyway.
    pub fn new(ui: &Ui, remarks: &[Remark], open: bool) -> Option<Self> {
        let first = remarks.first()?;
        let more = match remarks.len() {
            // Neither word is left alone on a line.
            n if n > 1 && !open => format!("+{}\u{a0}more", n - 1),
            _ => String::new(),
        };
        let text = if is_short(ui) {
            beginning(ui, &first.text, &more)
        } else {
            format!("{} {more}", first.text).trim_end().to_owned()
        };
        Some(Self {
            is_cut: !text.starts_with(&first.text),
            is_warning: first.is_warning,
            text,
        })
    }

    pub fn show(&self, ui: &mut Ui) {
        say(ui, &self.text, self.is_warning);
    }
}

/// Warnings stand out, and explanations do not.
pub fn say(ui: &mut Ui, text: &str, is_warning: bool) -> Response {
    let ink = ink(ui, is_warning);
    ui.add(Label::new(RichText::new(text).small().color(ink)).wrap())
}

fn ink(ui: &Ui, is_warning: bool) -> Color32 {
    let palette = palette(ui);
    if is_warning {
        palette.on_alert
    } else {
        palette.weak
    }
}

/// As many whole sentences of a remark as fit on one line, but at least the first, so
/// that in a short window the graph keeps the rest.
fn beginning(ui: &Ui, remark: &str, more: &str) -> String {
    let ends = remark.match_indices(". ").map(|(at, _)| at + 1);
    let told: Vec<String> = ends
        .chain([remark.len()])
        .map(|end| format!("{} {more}", &remark[..end]).trim_end().to_owned())
        .collect();
    let font = TextStyle::Small.resolve(ui.style());
    let fitting = |told: &&String| fits(ui, told, font.clone(), ui.available_width());
    let longest = told.iter().rev().find(fitting);
    longest.unwrap_or(&told[0]).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const SHORT: &str = "The object was clicked again once.";
    const LONG: &str = "The scale is short in the picture, so every length could be out by 2.1 %.";

    fn shown<'a>(warning: String, width: f32) -> Harness<'a> {
        let all = [warning, "You left out 1 point.".into()].map(Remark::warning);
        let mut window = Harness::builder()
            .with_size([width, 200.0])
            .build_ui(move |ui| {
                Headline::new(ui, &all, false).unwrap().show(ui);
            });
        window.run();
        window
    }

    fn height(window: &Harness<'_>, text: &str) -> f32 {
        let rect = window.get_by_label(text).rect();
        assert!(rect.right() <= 320.0, "{rect:?}");
        rect.height()
    }

    #[test]
    fn a_short_window_shows_whole_sentences_and_how_many_others_there_are() {
        let warning = format!("{SHORT} Positions can jump by about a pixel there.");
        let narrow = shown(warning.clone(), 240.0);
        let one_line = height(
            &shown(SHORT.into(), 320.0),
            &format!("{SHORT} +1\u{a0}more"),
        );
        assert_eq!(height(&narrow, &format!("{SHORT} +1\u{a0}more")), one_line);
        let wide = shown(warning.clone(), 800.0);
        wide.get_by_label(&format!("{warning} +1\u{a0}more"));
    }

    #[test]
    fn a_sentence_too_long_for_a_line_goes_on_below() {
        let one_line = height(
            &shown(SHORT.into(), 320.0),
            &format!("{SHORT} +1\u{a0}more"),
        );
        let long = height(&shown(LONG.into(), 240.0), &format!("{LONG} +1\u{a0}more"));
        assert!(long > 1.5 * one_line, "{long} and {one_line}");
    }
}
