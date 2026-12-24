//! What tracking asks, drawn on the video: the outlines to choose from, the circle being
//! drawn, and whether the circle found holds the whole object.

use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use crate::model::{Aim, Session};
use eframe::egui::{Color32, Frame, Margin, Panel, Response, RichText, Stroke, Ui};
use tracker_core::geom::Point;

/// Above the video, ask whether the program chose the right size. This waits for an answer
/// while tracking and everything else goes on.
pub fn show(ui: &mut Ui, session: &mut Session) {
    if !session.asks_size() {
        return;
    }
    let p = palette(ui);
    let frame = Frame::new()
        .fill(p.card)
        .inner_margin(Margin::symmetric(14, 3))
        .stroke(Stroke::new(1.0, p.line));
    Panel::top("whole object").frame(frame).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let is_here = session.shows_size();
            let question = if is_here {
                "Is the circle round the whole object?"
            } else {
                "Was the circle round the whole object?"
            };
            ui.label(RichText::new(question).size(15.0).color(p.ink));
            if !is_here && session.is_settled() && ui.button("Show the circle").clicked() {
                session.show_size();
            }
            if ui.button("Yes").clicked() {
                session.agree_to_size();
            }
            let hint = "Take back what was tracked with it, and draw the circle yourself.";
            if ui.button("No, draw it").on_hover_text(hint).clicked() {
                session.refuse_size();
            }
        });
    });
}

pub fn paint(ui: &Ui, session: &Session, view: View, target: Option<Point>) {
    match session.aim() {
        Aim::Outline => {
            let chosen = target.and_then(|at| session.outline_at(at));
            for outline in session.outlines().unwrap_or_default() {
                let is_chosen = chosen == Some(*outline);
                ring(ui, view, (outline.centre, outline.radius), is_chosen);
            }
        }
        Aim::Circle => {
            if let Some(circle) = session.circle() {
                ring(ui, view, circle, true);
            }
        }
        _ => {}
    }
}

/// One that shows on any picture: dark at the edges and coloured inside.
fn ring(ui: &Ui, view: View, (middle, radius): (Point, f64), is_lit: bool) {
    let painter = ui.painter().with_clip_rect(view.rect);
    let (at, radius) = (view.to_screen(middle), radius as f32 * view.scale);
    let (width, colour) = if is_lit {
        (3.0, palette(ui).now)
    } else {
        (1.5, Color32::WHITE)
    };
    let edge = Stroke::new(width + 2.0, Color32::from_black_alpha(170));
    painter.circle_stroke(at, radius, edge);
    painter.circle_stroke(at, radius, Stroke::new(width, colour));
}

/// Draw the circle from where the button went down to where it is now.
pub fn drag(ui: &Ui, response: &Response, session: &mut Session, screen: &mut Screen, view: View) {
    let ends = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos()));
    if response.dragged()
        && let (Some(from), Some(to)) = ends
    {
        screen.first_end = None;
        session.draw_circle(view.to_video(from), view.to_video(to));
    }
    if response.drag_stopped() {
        finish(session, screen);
    }
}

/// Two clicks draw it as well as a drag does.
pub fn click(session: &mut Session, screen: &mut Screen, at: Point) {
    match screen.first_end.take() {
        None => screen.first_end = Some(at),
        Some(middle) => {
            session.draw_circle(middle, at);
            finish(session, screen);
        }
    }
}

fn finish(session: &mut Session, screen: &Screen) {
    if let Some(frame) = screen.shown().filter(|_| !screen.is_blank()) {
        session.finish_circle(frame);
    }
}
