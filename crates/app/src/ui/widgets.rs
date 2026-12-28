//! Small pieces that several parts of the window use.

use super::signs::{self, Sign};
use super::theme::{BIG_BUTTON, palette};
use super::zoom::look_at;
use eframe::egui::{
    Button, Color32, Context, CursorIcon, Event, EventFilter, FontId, Id, Key, Modifiers, Pos2,
    Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, vec2,
};

/// Whether a text fits on one line of this width.
pub fn fits(ui: &Ui, text: &str, font: FontId, width: f32) -> bool {
    let line = ui
        .painter()
        .layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
    line.size().x <= width
}

/// The longest text to paste, in bytes. Far more would hold the window up while it is
/// drawn, and no box here needs it. A shorter one goes in whole: a limit on a box for a
/// number would cut it, and what is left could be another number.
const LONGEST_PASTE: usize = 1000;

pub fn is_short_paste(text: &str) -> bool {
    text.len() <= LONGEST_PASTE
}

/// Drop what is pasted unless this says yes. Call it before any box takes the text.
pub fn keep_pastes(ui: &Ui, mut keeps: impl FnMut(&str) -> bool) {
    // Not while the input is locked, as `keeps` may ask it something.
    let events = ui.input_mut(|input| std::mem::take(&mut input.events));
    let is_kept = |event: &Event| match event {
        // On Linux the middle button pastes too.
        Event::Paste(text) | Event::MiddleClickPaste { text, .. } => keeps(text),
        _ => true,
    };
    let events: Vec<Event> = events.into_iter().filter(is_kept).collect();
    ui.input_mut(|input| input.events = events);
}

/// Bring what the keyboard comes to into sight, as not all of a panel fits in a small window.
pub fn seen(response: Response) -> Response {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// For a box that takes one whole number. By itself such a box would leave out the space
/// in "1 5", and take 15.
pub fn whole_number(text: &str) -> Option<f64> {
    text.trim().parse::<u32>().ok().map(f64::from)
}

/// The last two clicks, with their times in seconds.
#[derive(Clone, Copy, Default)]
struct Clicks {
    last: Option<(f64, Pos2)>,
    before: Option<(f64, Pos2)>,
}

/// Call this before anything is drawn, for [`is_meant`].
pub fn watch_clicks(ctx: &Context) {
    let click = ctx.input(|i| {
        let at = i.pointer.interact_pos().filter(|_| i.pointer.any_click());
        at.map(|at| (i.time, at))
    });
    let Some(click) = click else {
        return;
    };
    ctx.data_mut(|data| {
        let clicks: &mut Clicks = data.get_temp_mut_or_default(Id::unique("last clicks"));
        // A frame can be drawn more than once.
        if clicks.last.is_none_or(|(time, _)| time != click.0) {
            clicks.before = clicks.last.replace(click);
        }
    });
}

/// Whether a button that takes work away was clicked on purpose. After a click a button can
/// come up where another one was, and the second half of a double click was not for it.
pub fn is_meant(button: &Response) -> bool {
    /// Seconds. The longest double click that systems have by default takes 0.5.
    const QUICK: f64 = 0.6;
    /// A hand moves a little between the two.
    const NEAR: f32 = 12.0;
    if !button.clicked() {
        return false;
    }
    // A key or a screen reader says itself which button it means.
    if !button.ctx.input(|i| i.pointer.any_click()) {
        return true;
    }
    let clicks: Option<Clicks> = button.ctx.data(|d| d.get_temp(Id::unique("last clicks")));
    let clicks = clicks.unwrap_or_default();
    match (clicks.before, clicks.last) {
        (Some((then, there)), Some((now, here))) => {
            now - then > QUICK || here.distance(there) > NEAR
        }
        _ => true,
    }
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

/// Something small to drag, or to move with the arrow keys once it has the
/// keyboard. Returns how far to move it, in points.
pub struct Handle {
    pub response: Response,
    pub moved: Option<Vec2>,
    /// Whether it was the pointer that moved it, and not the arrow keys.
    pub by_pointer: bool,
}

pub fn handle(ui: &Ui, at: Pos2, name: &str, nudge: f32) -> Handle {
    const REACH: f32 = 22.0;
    let id = Id::unique(name);
    let area = Rect::from_center_size(at, Vec2::splat(REACH));
    let response = ui.interact(area, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, ui.is_enabled(), name));
    let mut moved = None;
    // On a slow computer the last movement comes together with the release.
    let is_dragged = response.dragged() || response.drag_stopped();
    let by = ui.input(|i| i.pointer.delta());
    let by_pointer = is_dragged && by != Vec2::ZERO;
    if by_pointer {
        moved = Some(by);
    } else if response.has_focus() {
        keep_arrows(ui, id);
        moved = arrows(ui).map(|by| by * nudge);
        if moved.is_some() || response.gained_focus() {
            look_at(ui, at + moved.unwrap_or_default());
        }
    }
    let response = response.on_hover_and_drag_cursor(CursorIcon::Grab);
    Handle {
        response,
        moved,
        by_pointer,
    }
}

/// Where a handle is inside this frame, if it is. One that is being moved stays at the edge.
pub fn within(ui: &Ui, name: &str, at: Pos2, frame: Rect) -> Option<Pos2> {
    let (id, ctx) = (Id::unique(name), ui.ctx());
    let is_moved = ctx.is_being_dragged(id)
        || ctx.drag_stopped_id() == Some(id)
        || ctx.memory(|memory| memory.has_focus(id));
    (is_moved || frame.x_range().contains(at.x)).then(|| frame.clamp(at))
}

impl Handle {
    /// Whether the button is down on it, wherever the pointer has gone since.
    pub fn is_held(&self) -> bool {
        self.response.is_pointer_button_down_on() || self.response.dragged()
    }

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

/// Take the arrow keys pressed in this frame, as steps. Shift makes them ten
/// times as long.
pub fn arrows(ui: &Ui) -> Option<Vec2> {
    let keys = [
        (Key::ArrowLeft, vec2(-1.0, 0.0)),
        (Key::ArrowRight, vec2(1.0, 0.0)),
        (Key::ArrowUp, vec2(0.0, -1.0)),
        (Key::ArrowDown, vec2(0.0, 1.0)),
    ];
    let mut by = Vec2::ZERO;
    ui.input_mut(|i| {
        for (key, step) in keys {
            by += 10.0 * step * i.count_and_consume_key(Modifiers::SHIFT, key) as f32;
            by += step * i.count_and_consume_key(Modifiers::NONE, key) as f32;
        }
    });
    (by != Vec2::ZERO).then_some(by)
}
/// Show which box is being typed in, wherever it is. The edge that it has of its own then
/// takes the colour of selected text, which nobody can see on the box.
pub fn mark_typing(ui: &Ui) {
    let ctx = ui.ctx();
    if !ctx.text_edit_focused() {
        return;
    }
    let focused = ctx.memory(|memory| memory.focused());
    // Its response would take the keyboard away from a box in a dialog that has only begun.
    let field = |id| ctx.viewport(|now| now.this_pass.widgets.get(id).copied());
    let Some(field) = focused.and_then(field) else {
        return;
    };
    // Not over what hides a part of it, such as the end of a list that scrolls.
    let seen = field.interact_rect.expand(3.0);
    let ring = Stroke::new(2.0, palette(ui).accent);
    let painter = ctx.layer_painter(field.layer_id).with_clip_rect(seen);
    painter.rect_stroke(field.rect, 5.0, ring, StrokeKind::Outside);
}

/// What the key for commands is called on this computer.
pub fn command(ui: &Ui) -> &'static str {
    if ui.ctx().os().is_mac() {
        "Cmd"
    } else {
        "Ctrl"
    }
}
