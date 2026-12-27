//! The window before anything is open.

use super::brought::programs;
use super::theme::palette;
use super::widgets::main_button;
use crate::model::{Busy, Desk, Request};
use eframe::egui::{
    Align, Align2, Button, CentralPanel, Color32, FontId, Frame, Id, LayerId, Layout, Order, Rect,
    RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn show(ui: &mut Ui, desk: &mut Desk) {
    let p = palette(ui);
    let frame = Frame::new().fill(p.panel).inner_margin(16);
    CentralPanel::default().frame(frame).show(ui, |ui| {
        let space = ui.available_size();
        let picture = (space.y - 200.0).clamp(40.0, 230.0);
        ui.add_space(((space.y - picture - 200.0) / 2.0).max(0.0));
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            throw(ui, picture);
            ui.add_space(10.0);
            ui.label(RichText::new("Film something moving. Get its graph.").size(25.0));
            ui.add_space(10.0);
            if let Some(busy) = desk.busy() {
                wait(ui, desk, busy);
            } else {
                start(ui, desk);
            }
        });
    });
}

fn wait(ui: &mut Ui, desk: &mut Desk, busy: Busy) {
    ui.spinner();
    ui.label(match busy {
        Busy::Opening => "Opening it",
        Busy::MakingSample => "Making the sample clip",
    });
    if ui.button("Cancel").clicked() {
        desk.stop_opening();
    }
}

fn start(ui: &mut Ui, desk: &mut Desk) {
    if let Some(problem) = &desk.problem {
        let p = palette(ui);
        Frame::new()
            .fill(p.alert)
            .corner_radius(6)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_max_width(560.0);
                ui.label(RichText::new(problem).color(p.on_alert));
            });
    }
    let row = vec2(312.0, 36.0);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        if main_button(ui, "Choose a video").clicked() {
            desk.request(Request::AskWhatToOpen);
        }
        ui.label("or");
        let sample = Button::new("Try the sample clip").min_size(vec2(0.0, 34.0));
        if ui.add(sample).clicked() {
            desk.open_sample();
        }
    });
    ui.label(format!(
        "You can also drop a video, numbered pictures or their folder, a saved project or a project from {} here.",
        programs()
    ));
    let tip = "Keep the camera still and side-on, with something of known length in the picture.";
    ui.label(RichText::new(tip).small().weak());
}

/// A thrown ball, at equal times.
fn throw(ui: &mut Ui, height: f32) {
    const DOTS: usize = 13;
    let p = palette(ui);
    let width = (2.1 * height).min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let field = rect.shrink(12.0);
    let at = |i: usize| {
        let t = i as f32 / (DOTS - 1) as f32;
        let up = 4.0 * t * (1.0 - t);
        pos2(
            field.left() + t * field.width(),
            field.bottom() - up * field.height(),
        )
    };
    let painter = ui.painter();
    let path: Vec<_> = (0..DOTS).map(at).collect();
    let thin = Stroke::new(1.5, p.line);
    painter.extend(Shape::dashed_line(&path, thin, 5.0, 5.0));
    ground(ui, field);
    for (i, at) in path.into_iter().enumerate() {
        let last = i == DOTS - 4;
        painter.circle_filled(at, 5.0, p.data);
        if last {
            painter.circle_stroke(at, 11.0, Stroke::new(2.5, p.now));
        }
    }
}

fn ground(ui: &Ui, field: Rect) {
    let p = palette(ui);
    let painter = ui.painter();
    let line = Stroke::new(1.5, p.weak);
    let corner = pos2(field.left() - 10.0, field.bottom() + 10.0);
    painter.hline(corner.x..=field.right(), corner.y, line);
    painter.vline(corner.x, field.top()..=corner.y, line);
}

/// Shown while a file is held over the window.
pub fn drop_here(ui: &Ui) {
    let p = palette(ui);
    let all = ui.ctx().content_rect();
    let layer = LayerId::new(Order::Foreground, Id::unique("drop here"));
    let painter = ui.ctx().layer_painter(layer);
    painter.rect_filled(all, 0.0, Color32::from_black_alpha(170));
    let text = "Drop it to open it";
    let font = FontId::proportional(28.0);
    let middle = Align2::CENTER_CENTER;
    painter.text(all.center(), middle, text, font, Color32::WHITE);
    painter.rect_stroke(
        all.shrink(16.0),
        10.0,
        Stroke::new(3.0, p.now),
        StrokeKind::Inside,
    );
}
