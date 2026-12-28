//! Several graphs under one another, against the same time.
//!
//! One of them is the chosen one, which the menus above, the curves and the tools are about.
//! Each has a line above it with its name, which chooses it. Where there is no room to read all
//! of them, only some are drawn, with buttons for the others.

use super::signs::Sign;
use super::theme::palette;
use super::widgets::{fits, sign_button};
use crate::model::Session;
use eframe::egui::{
    Align, Button, FontId, Layout, Rect, RichText, Role, Separator, Stroke, Ui, UiBuilder,
    WidgetInfo, vec2,
};
use std::ops::Range;

pub const ADD: &str = "Add a graph below";
pub const REMOVE: &str = "Remove this graph";
const NEXT: &str = "Next graph";
const PREVIOUS: &str = "Previous graph";
const CHOSEN: &str = "Curves and tools use this graph";
const CHOOSE: &str = "Curves and tools then use this graph.";

/// A graph lower than this cannot be read.
const LEAST: f32 = 88.0;
/// What the numbers and the word along the bottom need. Only the lowest graph has them.
const TIMES: f32 = 34.0;
/// The line with the name.
const LINE: f32 = 20.0;
const GAP: f32 = 4.0;

/// How much more of the window each graph after the first is to have, before explanations that
/// nobody asked for get any.
pub const MORE: f32 = 120.0;

/// Where the graphs go that there is room for.
pub struct Places {
    /// Which of them are drawn.
    pub shown: Range<usize>,
    count: usize,
    /// Whether the line above all graphs has no room for the sign for zooming.
    is_narrow: bool,
    /// For each of those, its line and the graph itself.
    pub areas: Vec<(Rect, Rect)>,
}

impl Places {
    /// As many as can be read, one after another, with the chosen one among them.
    pub fn of(room: Rect, count: usize, chosen: usize, is_narrow: bool) -> Self {
        let height = room.height() - TIMES;
        let fitting = ((height + GAP) / (LINE + LEAST + GAP)).floor().max(1.0) as usize;
        let fitting = fitting.min(count);
        let first = (chosen + 1).saturating_sub(fitting);
        let shown = first..first + fitting;
        let gaps = GAP * (fitting - 1) as f32;
        let each = (height - gaps) / fitting as f32;
        let areas = (0..fitting).map(|at| {
            let top = room.top() + at as f32 * (each + GAP);
            let bottom = match at + 1 == fitting {
                true => room.bottom(),
                false => top + each,
            };
            let across = room.x_range();
            let line = Rect::from_x_y_ranges(across, top..=top + LINE);
            (line, Rect::from_x_y_ranges(across, top + LINE..=bottom))
        });
        Self {
            shown,
            count,
            is_narrow,
            areas: areas.collect(),
        }
    }

    fn hides_some(&self) -> bool {
        self.shown.len() < self.count
    }

    /// Which of those that are drawn the keys are for: the one under the pointer, or else the
    /// one that has the keyboard, or else the chosen one.
    pub fn with_keys(&self, ui: &Ui, chosen: usize) -> usize {
        let ctx = ui.ctx();
        let is_in = |at| {
            let at = self.areas.iter().position(|(_, area)| area.contains(at));
            at.map(|at| self.shown.start + at)
        };
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let pointer = pointer.filter(|at| ctx.layer_id_at(*at) == Some(ui.layer_id()));
        let focus = ctx.memory(|memory| memory.focused());
        let focus = focus.and_then(|id| ctx.read_response(id));
        let focus = focus.map(|response| response.rect.center());
        let under = pointer.and_then(is_in);
        under.or_else(|| focus.and_then(is_in)).unwrap_or(chosen)
    }
}

/// The lines of the menu that add a graph and take one away.
pub fn choices(ui: &mut Ui, session: &mut Session) {
    ui.add(Separator::default().spacing(4.0));
    let why = session.why_no_more_graphs().map(str::to_owned);
    let add = ui.add_enabled(why.is_none(), Button::new(ADD));
    let add = add.on_hover_text("Such as the velocity under the position, at the same times.");
    let add = add.on_disabled_hover_text(why.unwrap_or_default());
    if add.clicked() {
        // It can only be refused for a project that is full, which stays as it is.
        let _ = session.add_graph();
        // A key does not close a menu by itself.
        ui.close();
    }
    if session.graphs().len() > 1 {
        let remove = ui.add_enabled(session.is_settled(), Button::new(REMOVE));
        if remove.clicked() {
            let _ = session.remove_graph();
            ui.close();
        }
    }
}

/// The line above a graph, with its name or as much of that as there is room for. `more` adds
/// a sign to the one of the chosen graph.
pub fn line(
    ui: &mut Ui,
    session: &mut Session,
    places: &Places,
    (place, name, brief): (usize, &str, &str),
    more: impl FnOnce(&mut Ui, &mut Session),
) {
    let is_chosen = place == session.chosen_graph();
    let line = places.areas[place - places.shown.start].0;
    let builder = UiBuilder::new()
        .id_salt(("line of a graph", place))
        .max_rect(line)
        .layout(Layout::left_to_right(Align::Center));
    let outside = ui;
    let ui = &mut outside.new_child(builder);
    ui.spacing_mut().interact_size = vec2(26.0, LINE - 2.0);
    ui.spacing_mut().button_padding = vec2(6.0, 0.0);
    ui.spacing_mut().item_spacing.x = 6.0;
    let p = palette(ui);
    let font = FontId::proportional(13.0);
    let signs = match (
        is_chosen && places.hides_some(),
        is_chosen && places.is_narrow,
    ) {
        (true, true) => 150.0,
        (true, false) => 118.0,
        (false, true) => 32.0,
        (false, false) => 0.0,
    };
    let room = ui.available_width() - signs - 14.0;
    let shown = if fits(ui, name, font.clone(), room) {
        name
    } else {
        brief
    };
    let button = Button::selectable(is_chosen, RichText::new(shown).font(font));
    let button = ui.add(button.frame_when_inactive(true));
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, is_chosen, name));
    if !is_chosen {
        if button.on_hover_text(CHOOSE).clicked() {
            session.choose_graph(place);
        }
        return;
    }
    let y = button.rect.bottom() - 0.5;
    ui.painter()
        .hline(button.rect.x_range(), y, Stroke::new(2.0, p.accent));
    // They are the same buttons for every graph, or the keyboard would be lost with each step.
    let beside = Rect::from_x_y_ranges(button.rect.right() + 6.0..=line.right(), line.y_range());
    let spacing = ui.spacing().clone();
    let builder = UiBuilder::new()
        .id_salt("line of the chosen graph")
        .max_rect(beside)
        .layout(Layout::right_to_left(Align::Center));
    outside.scope_builder(builder, |ui| {
        *ui.spacing_mut() = spacing;
        if places.hides_some() {
            pager(ui, session, place, places.count);
        }
        if places.is_narrow {
            more(ui, session);
        }
        let font = FontId::proportional(12.0);
        if fits(ui, CHOSEN, font.clone(), ui.available_width() - 8.0) {
            let text = RichText::new(CHOSEN).font(font).color(p.weak);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(text));
        }
    });
}

/// To the graphs that there is no room for, from right to left.
fn pager(ui: &mut Ui, session: &mut Session, place: usize, count: usize) {
    let hint = "There is not enough room for all graphs. Make the window larger to see them.";
    let next = sign_button(ui, place + 1 < count, Sign::Below, NEXT, NEXT);
    if next.clicked() {
        session.choose_graph(place + 1);
    }
    let text = RichText::new(format!("{} of {count}", place + 1)).size(13.0);
    ui.label(text).on_hover_text(hint);
    let previous = sign_button(ui, place > 0, Sign::Above, PREVIOUS, PREVIOUS);
    if previous.clicked() {
        session.choose_graph(place - 1);
    }
}
