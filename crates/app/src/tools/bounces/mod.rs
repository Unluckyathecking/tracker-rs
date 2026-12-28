//! Bounces: where something struck the object, so that each side is worked out by itself.

mod model;

use super::{Canvas, Plugin};
use crate::model::Session;
use crate::ui::is_meant;
use crate::ui::theme::palette;
use eframe::egui::{Color32, RichText, Stroke, Ui};
use model::{Known, State};
use tracker_core::analysis::{AtBounce, Proposal};
use tracker_core::project::Bounce;

/// Proposals to list at a time. Accepting one makes room for the next.
const MOST_LISTED: usize = 20;

const APART: &str = "The two sides do not meet here, so the mark may be in the wrong place, or the \
     place of the object jumps.";

const RANGE: &str = "The ± is a 95 % range. It takes the motion on each side to be smooth right up \
     to the bounce. If you mark it between two frames, it also takes the bounce to be over in an \
     instant. A ball that touches the ground for 10 ms can have speeds 0.05 m/s further out. If \
     you mark it in a frame, it may have lasted a while, so the ± is larger.";

const INSIDE: &str = "There are points between these frames now. They get no speed, as nobody can \
     tell which side they are on. If you can see between which of them the bounce was, remove this \
     bounce and mark it there. The ± gets smaller.";

const CURVES: &str = "Speeds, accelerations and curves now use one side of a bounce at a time. A \
     curve takes the side with the most points, until you drag its ends on the graph.";

const NO_PROPOSAL: &str = "The program sees no other bounce. It can miss a gentle one, and any \
     with fewer than 4 points on a side.";
const CAMERA_MOVES: &str = "The program proposes no bounce while the motion of the camera is taken \
     out. Go to each and mark it yourself.";

#[derive(Default)]
pub struct Bounces {
    /// Kept, as the panel is drawn many times a second.
    known: Option<(State, Known)>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Bounces {
    fn known(&mut self, session: &Session) -> Known {
        let now = model::state(session);
        if self.known.as_ref().is_none_or(|(of, _)| *of != now) {
            self.known = Some((now, Known::of(session)));
        }
        self.known
            .as_ref()
            .map(|(_, known)| known.clone())
            .unwrap_or_default()
    }

    /// Mark a bounce at the frame on show.
    fn here(&mut self, ui: &mut Ui, session: &mut Session) {
        let here = model::here(session);
        if here == model::Here::default() {
            let frame = session.frame();
            let is_marked = |b: &Bounce| (b.before..=b.after).contains(&frame);
            ui.label(match session.object().bounces.iter().any(is_marked) {
                true => "A bounce is marked at this frame.",
                false => "Go to a frame between the first point and the last to mark a bounce.",
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for bounce in [here.between, here.during].into_iter().flatten() {
                let place = model::place(session.object(), bounce);
                if ui.button(format!("Mark {place}")).clicked() {
                    session.pause();
                    self.problem = session.mark_bounce(bounce, None).err();
                }
            }
        });
    }

    fn marked(&mut self, ui: &mut Ui, session: &mut Session, number: usize, bounce: &AtBounce) {
        let place = model::place(session.object(), bounce.mark);
        ui.label(RichText::new(format!("Bounce {number}, {place}")).strong());
        if bounce.is_apart {
            warn(ui, APART);
        }
        if bounce.inside > 1 {
            ui.label(INSIDE);
        }
        for line in model::lines(session, bounce) {
            ui.label(line);
        }
        ui.horizontal_wrapped(|ui| {
            go_to(ui, session, bounce.mark);
            if is_meant(&ui.button(format!("Remove bounce {number}"))) {
                self.problem = session.remove_bounce(bounce.mark).err();
            }
        });
        ui.add_space(8.0);
    }

    fn proposed(&mut self, ui: &mut Ui, session: &mut Session, proposal: &Proposal) {
        let (object, bounce) = (session.object(), proposal.bounce);
        let place = model::place(object, bounce);
        let old = proposal.instead_of;
        let old = old.and_then(|old| object.bounces.iter().position(|other| *other == old));
        let (title, button) = match old {
            Some(k) => (
                format!("Does bounce {} belong {place}?", k + 1),
                format!("Move bounce {} there", k + 1),
            ),
            None => (
                format!("Was there a bounce or a knock {place}?"),
                format!("Accept frames {} and {}", bounce.before, bounce.after),
            ),
        };
        ui.label(RichText::new(title).strong());
        ui.label(model::change(session, proposal.jump));
        ui.horizontal_wrapped(|ui| {
            go_to(ui, session, bounce);
            if is_meant(&ui.button(button)) {
                let done = session.mark_bounce(bounce, proposal.instead_of);
                self.problem = done.err();
            }
        });
        ui.add_space(8.0);
    }
}

fn go_to(ui: &mut Ui, session: &mut Session, bounce: Bounce) {
    let frame = bounce.before;
    if ui.button(format!("Go to frame {frame}")).clicked() {
        session.pause();
        session.show(frame);
    }
}

fn warn(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(palette(ui).on_alert));
}

impl Plugin for Bounces {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Bounces"
    }

    // The search finds these words too, and this tool is near the top of the list. None of
    // them may be a word that someone looks for another tool with.
    fn about(&self) -> &'static str {
        "Pin down a bounce or a knock, so that nothing is fitted across it."
    }

    fn search(&self) -> &'static str {
        "hit kick impact rebound jolt"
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
        "Go to the bounce and mark it, or accept a proposal.".into()
    }

    /// Where each bounce was, between the places on either side of it.
    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let object = session.object();
        let painter = canvas.painter();
        for (k, bounce) in object.bounces.iter().enumerate() {
            let ends = [bounce.before, bounce.after].map(|frame| object.marks.get(&frame));
            let [Some(before), Some(after)] = ends else {
                continue;
            };
            let at = (before.pixel + after.pixel) * 0.5;
            // The picture has moved on if the camera moved.
            let Some(at) = session.seen_in(at, bounce.before, session.frame()) else {
                continue;
            };
            let middle = canvas.to_screen(at);
            let width = if canvas.is_active { 2.5 } else { 1.2 };
            let edge = Stroke::new(width + 2.0, Color32::from_black_alpha(170));
            painter.circle_stroke(middle, 6.0, edge);
            painter.circle_stroke(middle, 6.0, Stroke::new(width, canvas.colour()));
            let is_near = |frame| (bounce.before..=bounce.after).contains(&frame);
            if canvas.is_active && canvas.frame.is_some_and(is_near) {
                canvas.label(at, &format!("Bounce {}", k + 1));
            }
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let known = self.known(session);
        self.here(ui, session);
        if let Some(why) = &self.problem {
            warn(ui, why);
        }
        ui.add_space(8.0);
        // A mark in the wrong place comes before all that was worked out from it.
        let (moved, new): (Vec<_>, Vec<_>) = known
            .proposed
            .iter()
            .partition(|proposal| proposal.instead_of.is_some());
        for proposal in moved {
            self.proposed(ui, session, proposal);
        }
        for (k, bounce) in known.marked.iter().enumerate() {
            self.marked(ui, session, k + 1, bounce);
        }
        for proposal in new.iter().take(MOST_LISTED) {
            self.proposed(ui, session, proposal);
        }
        if new.len() > MOST_LISTED {
            let all = new.len();
            ui.label(format!(
                "Only the first {MOST_LISTED} of {all} that the program sees are listed."
            ));
        }
        if new.is_empty() {
            let moves = session.needs_still_camera().is_some();
            ui.label(if moves { CAMERA_MOVES } else { NO_PROPOSAL });
        }
        if known.marked.is_empty() {
            return;
        }
        ui.label(CURVES);
        ui.label(RANGE);
        let not_covered = &session.analysis().not_covered;
        if !not_covered.is_empty() {
            ui.label(not_covered);
        }
    }
}

#[cfg(test)]
mod tests;
