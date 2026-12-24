//! What to know before trusting the results. The first always stays in sight, and so does
//! advice.

use super::theme::{is_short, palette};
use super::widgets::fits;
use crate::model::Remark;
use eframe::egui::{Color32, Label, Response, RichText, TextStyle, Ui};

/// The most serious remark, or its beginning, and how many more there are. Advice is told
/// with it, however serious the other one is, and never takes its place.
#[derive(Clone)]
pub struct Headline {
    text: String,
    is_warning: bool,
    /// Advice on a line of its own.
    advice: Option<String>,
    /// Whether some of the remark was left out.
    pub is_cut: bool,
}

impl Headline {
    /// `open` is whether the others show anyway.
    pub fn new(ui: &Ui, remarks: &[Remark], open: bool) -> Option<Self> {
        let first = remarks.first()?;
        let other = if first.is_advice {
            remarks.get(1).filter(|_| is_short(ui))
        } else {
            remarks.iter().find(|remark| remark.is_advice)
        };
        let other = other.map(|remark| remark.text.as_str());
        let more = match remarks.len() - 1 - usize::from(other.is_some()) {
            // Neither word is left alone on a line.
            n if n > 0 && !open => format!("+{n}\u{a0}more"),
            _ => String::new(),
        };
        let (text, below) = match other {
            Some(other) if is_short(ui) => (both(ui, &first.text, other, &more), None),
            None if is_short(ui) => (beginning(ui, &first.text, &more), None),
            _ => (told(&first.text, &more), other.map(str::to_owned)),
        };
        let is_whole = |remark: &str| text.contains(remark) || below.as_deref() == Some(remark);
        Some(Self {
            is_cut: !(is_whole(&first.text) && other.is_none_or(is_whole)),
            is_warning: first.is_warning,
            advice: below,
            text,
        })
    }

    /// Whether all of a remark is in it.
    pub fn tells(&self, remark: &Remark) -> bool {
        self.text.contains(&remark.text) || self.advice.as_ref() == Some(&remark.text)
    }

    pub fn show(&self, ui: &mut Ui) {
        say(ui, &self.text, self.is_warning);
        if let Some(advice) = &self.advice {
            say(ui, advice, false);
        }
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

fn told(remark: &str, more: &str) -> String {
    format!("{remark} {more}").trim_end().to_owned()
}

/// Two remarks on one line, or at least the first sentence of each.
fn both(ui: &Ui, first: &str, second: &str, more: &str) -> String {
    let whole = told(&format!("{first} {second}"), more);
    if fits(
        ui,
        &whole,
        TextStyle::Small.resolve(ui.style()),
        ui.available_width(),
    ) {
        return whole;
    }
    let sentence = |remark: &str| {
        let end = remark.find(". ").map_or(remark.len(), |at| at + 1);
        remark[..end].to_owned()
    };
    told(&format!("{} {}", sentence(first), sentence(second)), more)
}

/// As many whole sentences of a remark as fit on one line, but at least the first, so
/// that in a short window the graph keeps the rest.
fn beginning(ui: &Ui, remark: &str, more: &str) -> String {
    let ends = remark.match_indices(". ").map(|(at, _)| at + 1);
    let told: Vec<String> = ends
        .chain([remark.len()])
        .map(|end| told(&remark[..end], more))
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

    /// The advice stays in sight whatever comes first, and is not counted as left out.
    #[test]
    fn advice_is_told_with_a_warning_whether_or_not_the_window_is_short() {
        let advice = Remark {
            text: "Note: This object moved fast. Check some places.".into(),
            is_warning: false,
            is_advice: true,
        };
        let warning = format!("{SHORT} Positions can jump by about a pixel there.");
        let all = [warning.clone(), "You left out 1 point.".into()].map(Remark::warning);
        let all = [&all[..], std::slice::from_ref(&advice)].concat();
        for (size, told, is_cut) in [
            (
                [400.0, 200.0],
                vec![format!(
                    "{SHORT} Note: This object moved fast. +1\u{a0}more"
                )],
                true,
            ),
            (
                [900.0, 200.0],
                vec![format!("{warning} {} +1\u{a0}more", advice.text)],
                false,
            ),
            (
                [400.0, 900.0],
                vec![format!("{warning} +1\u{a0}more"), advice.text.clone()],
                false,
            ),
        ] {
            let all = all.clone();
            let mut window = Harness::builder().with_size(size).build_ui(move |ui| {
                let headline = Headline::new(ui, &all, false).unwrap();
                assert_eq!(headline.is_cut, is_cut);
                headline.show(ui);
            });
            window.run();
            for text in &told {
                window.get_by_label(text);
            }
        }
    }

    /// Nor does it push out what came first until now.
    #[test]
    fn an_explanation_stays_in_sight_after_advice() {
        let remark = |text: &str, is_advice| Remark {
            text: text.into(),
            is_warning: false,
            is_advice,
        };
        let advice = remark("Note: This object moved fast. Check some places.", true);
        let all = [advice, remark(SHORT, false), remark(LONG, false)];
        let mut window = Harness::builder()
            .with_size([240.0, 200.0])
            .build_ui(move |ui| {
                let headline = Headline::new(ui, &all, false).unwrap();
                let told = all.each_ref().map(|remark| headline.tells(remark));
                assert_eq!((headline.is_cut, told), (true, [false, true, false]));
                headline.show(ui);
            });
        window.run();
        window.get_by_label(&format!(
            "Note: This object moved fast. {SHORT} +1\u{a0}more"
        ));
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
