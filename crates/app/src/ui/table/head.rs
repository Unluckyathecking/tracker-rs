//! The headings of the table, which sort it and select whole columns.

use super::Pane;
use super::grid::{FONT, PAD, Places, one_line};
use crate::model::View;
use crate::ui::theme::palette;
use eframe::egui::{
    Id, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use tracker_core::table::Direction;

/// Room for the sign that shows the order.
pub const SIGN: f32 = 14.0;

/// `area` is what is left of the row above the lines, which have been scrolled. Clicks
/// that select go on to the table with this name.
pub fn show(ui: &Ui, area: Rect, pane: &mut Pane, view: &View, places: &Places<'_>, table: Id) {
    let p = palette(ui);
    ui.painter().rect_filled(area, 0.0, p.card);
    for column in 0..places.columns() {
        let across = places.across(column);
        let mut rect = Rect::from_x_y_ranges(across, area.y_range());
        if column > 0 {
            let clear = places.across(0).max;
            rect = rect.intersect(Rect::everything_right_of(clear));
        }
        rect = rect.intersect(area);
        if rect.width() > 1.0 {
            heading(ui, rect, pane, view, column, table);
        }
    }
    let line = Stroke::new(1.0, p.line);
    ui.painter().hline(area.x_range(), area.bottom(), line);
}

fn heading(ui: &Ui, rect: Rect, pane: &mut Pane, view: &View, column: usize, table: Id) {
    let name = view.table.columns()[column].name.as_str();
    let direction = pane.sheet.direction(name);
    let words = match direction {
        Some(Direction::Up) => format!("{}, smallest first", view.heading(column)),
        Some(Direction::Down) => format!("{}, largest first", view.heading(column)),
        None => view.heading(column),
    };
    let id = table.with(("heading", name));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
    paint(ui, &response, pane, view, column, direction);
    let response = response.on_hover_text(format!("{name}. Click to sort by it."));
    response.context_menu(|ui| menu(ui, pane, view, column, name, table));
    if response.clicked() {
        if ui.input(|i| i.modifiers.shift) {
            select(ui, pane, view, column, true, table);
        } else {
            pane.sheet.turn(name);
            pane.to_top = true;
        }
        ui.ctx().request_repaint();
    }
}

fn select(ui: &Ui, pane: &mut Pane, view: &View, column: usize, extend: bool, table: Id) {
    pane.sheet.select_column(view, column, extend);
    ui.memory_mut(|m| m.request_focus(table));
}

fn menu(ui: &mut Ui, pane: &mut Pane, view: &View, column: usize, name: &str, table: Id) {
    for (words, order) in [
        ("Smallest first", Some((name, Direction::Up))),
        ("Largest first", Some((name, Direction::Down))),
        ("In order of time", None),
    ] {
        if ui.button(words).clicked() {
            pane.sheet.sort(order);
            pane.to_top = true;
        }
    }
    if ui.button("Select this column").clicked() {
        select(ui, pane, view, column, false, table);
    }
    if column > 0 && ui.button("Hide this column").clicked() {
        pane.sheet.show_column(name, false);
    }
}

fn paint(
    ui: &Ui,
    response: &Response,
    pane: &Pane,
    view: &View,
    column: usize,
    direction: Option<Direction>,
) {
    let p = palette(ui);
    let rect = response.rect;
    let painter = ui.painter().with_clip_rect(rect);
    let is_lit = response.hovered() || response.has_focus();
    painter.rect_filled(rect, 0.0, if is_lit { p.button_hovered } else { p.card });
    let selection = pane.sheet.selection();
    if selection.is_some_and(|s| s.is_range() && s.columns().contains(&column)) {
        painter.rect_filled(rect, 0.0, p.accent.gamma_multiply(0.25));
    }
    let ink = if direction.is_some() { p.ink } else { p.weak };
    let words = one_line(ui, view.heading(column), rect.width() - PAD, FONT, ink);
    let at = pos2(rect.left() + PAD, rect.center().y - 0.5 * words.size().y);
    let end = at.x + words.size().x;
    painter.galley(at, words, ink);
    if let Some(direction) = direction {
        let at = pos2((end + 8.0).min(rect.right() - 6.0), rect.center().y);
        let tip = if direction == Direction::Up {
            -4.0
        } else {
            4.0
        };
        let corners = [vec2(-4.0, -tip), vec2(4.0, -tip), vec2(0.0, tip)];
        let corners = corners.map(|corner| at + corner).to_vec();
        painter.add(Shape::convex_polygon(corners, ink, Stroke::NONE));
        // As bold as the font gets.
        let under = Stroke::new(2.0, ink);
        painter.hline(rect.x_range(), rect.bottom() - 1.0, under);
    }
    if response.has_focus() {
        let ring = Stroke::new(2.0, p.accent);
        painter.rect_stroke(rect, 2.0, ring, StrokeKind::Inside);
    }
}
