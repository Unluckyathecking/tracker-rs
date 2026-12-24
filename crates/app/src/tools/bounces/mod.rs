//! Bounces: where the object hit something, so that speeds are not smoothed across it.

use super::Plugin;
use crate::model::Session;
use crate::ui::theme::palette;
use eframe::egui::{RichText, Ui};

const WHY: &str = "Each speed comes from several points. Across a bounce or a hit, that gives a \
     speed the object never had. Mark the bounce, and each side is worked out alone.";

const NOT_LOOKED_FOR: &str = "The program does not look for bounces. If one is not marked, the \
     speeds beside it are wrong.";

#[derive(Default)]
pub struct Bounces {
    /// Why the last one could not be marked.
    problem: Option<String>,
}

impl Plugin for Bounces {
    fn key(&self) -> &'static str {
        "bounces"
    }

    fn name(&self) -> &'static str {
        "Bounces and hits"
    }

    fn about(&self) -> &'static str {
        "Mark where the object bounced, to get the right speed on each side."
    }

    fn search(&self) -> &'static str {
        "bounce collision impact kick split sudden change"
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
        "Go to the frame where it bounced, then press the button.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let frame = session.frame();
        if ui.button(format!("It bounced at frame {frame}")).clicked() {
            session.pause();
            self.problem = session.add_bounce().err();
        }
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        ui.add_space(8.0);
        for (before, after) in session.bounces() {
            let name = format!("Bounce between frames {before} and {after}");
            ui.label(RichText::new(name).strong());
            ui.horizontal_wrapped(|ui| {
                if ui.button(format!("Go to frame {after}")).clicked() {
                    session.pause();
                    session.show(after);
                }
                if ui.button(format!("Remove bounce at {after}")).clicked() {
                    self.problem = None;
                    session.remove_bounce(after);
                }
            });
            ui.add_space(8.0);
        }
        ui.label(WHY);
        ui.label(NOT_LOOKED_FOR);
    }
}
