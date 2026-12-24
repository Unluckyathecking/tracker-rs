//! Gaps: which frames have no point, and estimates for the short ones.

use super::{Canvas, Plugin};
use crate::model::{MOST_GAPS, Session, name_of, told};
use crate::ui::gaps::KEY;
use crate::ui::theme::palette;
use eframe::egui::{Color32, RichText, Stroke, Ui};
use tracker_core::analysis::{Estimate, Estimates, Gap, Quantity};

const NOT_USED: &str = "Estimates are not in the table, and no speed, curve or average uses them.";

const PASSED_OVER: &str = "Frames that you passed over while placing points by hand do not count.";

const RANGE: &str = "The ± is a 95 % range if the motion was smooth. It does not allow for a bounce \
     or a push in the gap.";

#[derive(Default)]
pub struct Gaps {
    /// The gap that could not be filled just now, and why. It holds for this revision of
    /// the project only, as places can be checked or moved since.
    refused: Option<(Gap, u64, String)>,
}

impl Gaps {
    fn row(&mut self, ui: &mut Ui, session: &mut Session, gap: &Gap) {
        let name = name_of(gap);
        ui.label(RichText::new(&name).strong());
        let found = session.estimates_in(gap).cloned();
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("Go to frame {}", gap.first)).clicked() {
                session.pause();
                session.show(gap.first);
            }
            let (verb, small) = match found {
                Some(_) => ("Remove estimates for", name.to_lowercase()),
                None => ("Estimate", name.to_lowercase()),
            };
            if ui.button(format!("{verb} {small}")).clicked() {
                self.refused = None;
                match found {
                    Some(_) => session.empty(gap),
                    None => {
                        let refused = session.fill(gap).err();
                        self.refused = refused.map(|why| (*gap, session.revision(), why));
                    }
                }
            }
        });
        let now = (*gap, session.revision());
        let refused = self.refused.iter().find(|(of, at, _)| (*of, *at) == now);
        match (&found, refused) {
            (Some(Ok(found)), _) => estimated(ui, session, found),
            (Some(Err(why)), _) | (None, Some((.., why))) => warn(ui, why),
            (None, None) => {}
        }
        ui.add_space(8.0);
    }
}

fn warn(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(palette(ui).on_alert));
}

fn estimated(ui: &mut Ui, session: &Session, found: &Estimates) {
    if found.is_doubtful {
        warn(ui, &found.warning);
    } else {
        ui.label(&found.warning);
    }
    for estimate in &found.points {
        ui.label(RichText::new(reading(session, estimate)).small());
    }
}

/// Such as `Frame 20, estimated: x = 0.512 m ± 0.004 m, y = …`.
fn reading(session: &Session, estimate: &Estimate) -> String {
    let analysis = session.analysis();
    let value = |quantity: Quantity| {
        let value = analysis.estimated(estimate, quantity)?;
        let value = told(value, &analysis.unit);
        Some(format!("{} = {value}", quantity.symbol()))
    };
    let values = [Quantity::X, Quantity::Y].into_iter().filter_map(value);
    let values: Vec<String> = values.collect();
    format!("Frame {}, estimated: {}", estimate.frame, values.join(", "))
}

impl Plugin for Gaps {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Gaps between points"
    }

    fn about(&self) -> &'static str {
        "See which frames have no point, and estimate short gaps."
    }

    fn search(&self) -> &'static str {
        "missing fill interpolate autofill hole lost skipped"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        if session.object().marks.is_empty() {
            return Some("Follow the object or mark it by hand first.".into());
        }
        session.problem().map(str::to_owned)
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        "Stripes under the video and on the graph show the gaps.".into()
    }

    /// Hollow, as on the graph.
    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let painter = canvas.painter();
        let width = if canvas.is_active { 2.0 } else { 1.2 };
        for estimate in session.estimates() {
            let at = canvas.to_screen(estimate.pixel);
            let is_shown = canvas.frame == Some(estimate.frame);
            let radius = if is_shown { 7.0 } else { 3.6 };
            let edge = Stroke::new(width + 2.0, Color32::from_black_alpha(170));
            painter.circle_stroke(at, radius, edge);
            painter.circle_stroke(at, radius, Stroke::new(width, Color32::WHITE));
            if is_shown {
                canvas.label(estimate.pixel, "Estimate");
            }
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let gaps = session.analysis().gaps.clone();
        if gaps.is_empty() {
            ui.label("No points are missing between the first one and the last.");
            if session.analysis().rows.iter().any(|row| row.by_hand) {
                ui.label(PASSED_OVER);
            }
            return;
        }
        for gap in gaps.iter().take(MOST_GAPS) {
            self.row(ui, session, gap);
        }
        if gaps.len() > MOST_GAPS {
            ui.label(format!(
                "Only the first {MOST_GAPS} of {} gaps are listed.",
                gaps.len()
            ));
        }
        ui.label(NOT_USED);
        if session.estimates().next().is_some() {
            ui.label(RANGE);
            let not_covered = &session.analysis().not_covered;
            if !not_covered.is_empty() {
                ui.label(not_covered);
            }
        }
    }
}
