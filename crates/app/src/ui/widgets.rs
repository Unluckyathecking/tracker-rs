//! Small pieces that several parts of the window use.

use super::signs::{self, Sign};
use super::theme::{BIG_BUTTON, palette};
use eframe::egui::{
    Button, Color32, CursorIcon, Event, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect,
    Response, RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, vec2,
};

/// Whether a text fits on one line of this width.
pub fn fits(ui: &Ui, text: &str, font: FontId, width: f32) -> bool {
    let line = ui
        .painter()
        .layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
    line.size().x <= width
}

/// The one button that is the obvious next thing to press.
pub fn main_button(ui: &mut Ui, text: &str) -> Response {
    main_button_if(ui, true, text)
}

pub fn main_button_if(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    let p = palette(ui);
    let text = RichText::new(text).color(p.on_accent);
    let button = Button::new(text).fill(p.accent).min_size(BIG_BUTTON);
    ui.add_enabled(enabled, button)
}

/// A button whose face is a sign, with a name for screen readers and a tooltip.
pub fn sign_button(ui: &mut Ui, enabled: bool, sign: Sign, name: &str, hint: &str) -> Response {
    let button = Button::new("").min_size(ui.spacing().interact_size);
    let response = ui.add_enabled(enabled, button);
    paint_sign(ui, &response, sign);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    response.on_hover_text(hint).on_disabled_hover_text(hint)
}

/// Paint a sign on a button that has been added.
pub fn paint_sign(ui: &Ui, button: &Response, sign: Sign) {
    let enabled = button.enabled();
    let ink = ui.style().interact(button).fg_stroke.color;
    let visuals = ui.visuals();
    let ink = if enabled {
        ink
    } else {
        let off = visuals.widgets.inactive.fg_stroke.color;
        off.gamma_multiply(visuals.disabled_alpha)
    };
    signs::paint(ui.painter(), sign, button.rect.center(), ink);
}

/// How wide and high the area is that takes hold of a handle, in points.
pub const REACH: f32 = 22.0;

/// Something small to drag, or to move with the arrow keys once it has the
/// keyboard. Returns how far to move it, in points.
pub struct Handle {
    pub response: Response,
    pub moved: Option<Vec2>,
}

pub fn handle(ui: &Ui, at: Pos2, name: &str, nudge: f32) -> Handle {
    let id = Id::unique(name);
    let area = Rect::from_center_size(at, Vec2::splat(REACH));
    let response = ui.interact(area, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, ui.is_enabled(), name));
    let mut moved = None;
    if response.dragged() && response.drag_delta() != Vec2::ZERO {
        moved = Some(response.drag_delta());
    } else if response.has_focus() {
        keep_arrows(ui, id);
        moved = arrows(ui).map(|by| by * nudge);
    }
    let response = response.on_hover_and_drag_cursor(CursorIcon::Grab);
    Handle { response, moved }
}

impl Handle {
    /// Whether a movement has come to its end.
    pub fn is_let_go(&self) -> bool {
        self.response.drag_stopped() || self.response.lost_focus()
    }

    pub fn is_lit(&self) -> bool {
        self.response.hovered() || self.response.dragged() || self.response.has_focus()
    }

    pub fn paint(&self, ui: &Ui, at: Pos2, fill: Color32) {
        let radius = if self.is_lit() { 8.0 } else { 6.0 };
        let painter = ui.painter();
        painter.circle(at, radius, fill, Stroke::new(2.0, Color32::WHITE));
        painter.circle_stroke(at, radius + 1.5, Stroke::new(1.0, Color32::BLACK));
        if self.response.has_focus() {
            painter.circle_stroke(at, radius + 5.0, Stroke::new(2.0, palette(ui).now));
        }
    }
}

/// Let a widget with the keyboard have the arrow keys to itself.
pub fn keep_arrows(ui: &Ui, id: Id) {
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
}

/// Take the arrow keys pressed in this frame, as steps.
pub fn arrows(ui: &Ui) -> Option<Vec2> {
    let mut by = Vec2::ZERO;
    ui.input_mut(|i| {
        i.events.retain(|event| {
            let one = step(event);
            by += one.unwrap_or_default();
            one.is_none()
        });
    });
    (by != Vec2::ZERO).then_some(by)
}

/// The step that an arrow key stands for. Shift makes it ten times as long.
pub fn step(event: &Event) -> Option<Vec2> {
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    let one = match key {
        Key::ArrowLeft => vec2(-1.0, 0.0),
        Key::ArrowRight => vec2(1.0, 0.0),
        Key::ArrowUp => vec2(0.0, -1.0),
        Key::ArrowDown => vec2(0.0, 1.0),
        _ => return None,
    };
    if modifiers.matches_logically(Modifiers::SHIFT) {
        Some(10.0 * one)
    } else {
        modifiers.matches_logically(Modifiers::NONE).then_some(one)
    }
}
