//! The tape under the video: a dot for each point, like the strip that a ticker
//! timer punches, and the controls to move along it.

use super::given::{self, Told};
use super::playing;
use super::screen::Screen;
use super::signs::Sign;
use super::speed;
use super::theme::{is_short, palette};
use super::trim;
use super::widgets::{arrows, keep_arrows, sign_button};
use crate::model::{Session, Step};
use eframe::egui::{
    Align, Color32, CursorIcon, Frame, Id, Layout, Margin, Painter, Panel, Rect, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

/// With less than this, the tape is hard to drag along.
const LEAST_TAPE: f32 = 150.0;

/// Where the frames are along the tape.
#[derive(Clone, Copy)]
pub struct Strip {
    left: f32,
    width: f32,
    last: usize,
}

impl Strip {
    pub fn x(self, frame: usize) -> f32 {
        self.left + self.width * frame as f32 / self.last.max(1) as f32
    }

    /// The frame nearest to a place.
    pub fn frame(self, x: f32) -> usize {
        let part = (x - self.left) / self.width.max(1.0);
        (part.clamp(0.0, 1.0) * self.last as f32).round() as usize
    }
}

pub fn show(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    let frame = Frame::new()
        .fill(palette(ui).panel)
        .inner_margin(Margin::symmetric(12, if is_short(ui) { 2 } else { 6 }));
    Panel::bottom("timeline")
        .frame(frame)
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                buttons(ui, session);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    given(ui, session);
                    let room = ui.available_width() - beside(ui);
                    playing::readout(ui, session, screen, room);
                    playing::button(ui, session);
                    tape(ui, session, screen);
                });
            });
        });
}

/// Room for the menu, and for a tape that can be dragged along.
fn beside(ui: &Ui) -> f32 {
    let spacing = ui.spacing();
    let menu = spacing.interact_size.x + 2.0 * spacing.item_spacing.x;
    menu + LEAST_TAPE + 2.0 * trim::ROOM
}

fn buttons(ui: &mut Ui, session: &mut Session) {
    let settled = session.is_settled();
    if sign_button(
        ui,
        settled,
        Sign::Back,
        "Back one frame",
        "Back one frame (left arrow)",
    )
    .clicked()
    {
        session.step_by(-1);
    }
    let playing = session.is_playing();
    let (sign, name) = if playing {
        (Sign::Pause, "Pause")
    } else {
        (Sign::Play, "Play")
    };
    if sign_button(ui, settled, sign, name, &format!("{name} (Space)")).clicked() {
        if playing {
            session.pause();
        } else {
            session.play();
        }
    }
    if sign_button(
        ui,
        settled,
        Sign::On,
        "On one frame",
        "On one frame (right arrow)",
    )
    .clicked()
    {
        session.step_by(1);
    }
}

fn tape(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let (all, _) = ui.allocate_exact_size(size, Sense::hover());
    let rect = all.shrink2(vec2(trim::ROOM, 0.0));
    let response = ui.interact(rect, Id::unique("tape"), Sense::click_and_drag());
    let enabled = session.is_settled();
    let shown = screen.shown().unwrap_or(0);
    response.widget_info(|| WidgetInfo::slider(enabled, shown as f64, "Frame"));
    let strip = Strip {
        left: rect.left() + 8.0,
        width: rect.width() - 16.0,
        last: session.clip.last(),
    };
    if enabled {
        if let Some(at) = response.interact_pointer_pos() {
            session.pause();
            session.show(strip.frame(at.x));
        }
        if response.has_focus() {
            keep_arrows(ui, response.id);
            if let Some(by) = arrows(ui) {
                session.step_by((by.x - by.y) as isize);
            }
        }
        if let Some(frames) = playing::wheel(ui, &response) {
            session.step_by(frames);
        }
        // The right button has just brought up the frame it was pressed on.
        response.context_menu(|ui| trim::menu(ui, session));
    }
    paint(ui, session, rect, response.has_focus(), strip);
    trim::paint(ui, session, rect, strip);
    trim::handles(ui, session, rect, strip);
    playhead(ui, rect, strip.x(shown));
    response.on_hover_cursor(CursorIcon::PointingHand);
}

fn paint(ui: &Ui, session: &Session, rect: Rect, focused: bool, strip: Strip) {
    let p = palette(ui);
    let painter = ui.painter();
    let edge = if focused {
        Stroke::new(2.0, p.accent)
    } else {
        Stroke::new(1.0, p.line)
    };
    painter.rect(rect, 3.0, p.tape, edge, StrokeKind::Inside);
    let y = rect.center().y;
    let spacing = strip.x(1) - strip.x(0);
    let radius = (0.4 * spacing).clamp(0.8, 2.6);
    let mut before = f32::NEG_INFINITY;
    for (frame, mark) in &session.object().marks {
        let x = strip.x(*frame);
        // On a long clip many points share a place.
        if x - before < 0.5 {
            continue;
        }
        before = x;
        if mark.run.is_none() {
            let square = Rect::from_center_size(pos2(x, y), vec2(1.8, 1.8) * radius);
            painter.rect_filled(square, 0.0, p.fit);
        } else {
            painter.circle_filled(pos2(x, y), radius, p.data);
        }
    }
    if session.step() == Step::Graph
        && let Some(trouble) = session.trouble()
    {
        trouble_mark(painter, strip.x(trouble.frame), rect, p.fit);
    }
}

fn trouble_mark(painter: &Painter, x: f32, rect: Rect, colour: Color32) {
    let stroke = Stroke::new(1.5, colour);
    painter.vline(x, rect.y_range().shrink(4.0), stroke);
}

fn playhead(ui: &Ui, rect: Rect, x: f32) {
    let now = palette(ui).now;
    let painter = ui.painter();
    let shadow = Stroke::new(5.0, Color32::from_black_alpha(150));
    painter.vline(x, rect.y_range(), shadow);
    painter.vline(x, rect.y_range(), Stroke::new(3.0, now));
    painter.circle(
        pos2(x, rect.top() + 1.0),
        5.0,
        now,
        Stroke::new(1.0, Color32::from_black_alpha(150)),
    );
}

/// The speed of filming and the length, in fewer words where the tape needs the room.
fn given(ui: &mut Ui, session: &mut Session) {
    let (told, length) = (given::speed(session), given::length(session));
    let all: Vec<&Told> = length.iter().chain([&told]).collect();
    let rest = playing::clock_width(ui, session) + beside(ui);
    let is_short = given::is_tight(ui, &all, rest);
    if is_short {
        // For the rest of the row too.
        let spacing = ui.spacing_mut();
        spacing.button_padding.x = 4.0;
        spacing.item_spacing.x = 4.0;
        spacing.interact_size.x = 24.0;
    }
    let settled = session.is_settled();
    ui.add_enabled_ui(settled, |ui| speed::button(ui, session, &told, is_short));
    if let Some(length) = &length {
        given::show_length(ui, session, length, is_short);
    }
}
