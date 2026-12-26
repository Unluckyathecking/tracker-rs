//! The headings of the table, which sort it.

use super::grid::{FONT, PAD, Places, one_line};
use super::{DataTable, model::View};
use crate::ui::theme::palette;
use eframe::egui::{
    Id, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use tracker_core::table::Direction;

/// Room for the sign that shows the order.
pub const SIGN: f32 = FONT;

/// `area` is above the rows, which have been scrolled. `table` is what the names of the
/// headings are made from.
pub fn show(
    ui: &Ui,
    area: Rect,
    tool: &mut DataTable,
    view: &View,
    places: &Places<'_>,
    table: Id,
) {
    let p = palette(ui);
    ui.painter().rect_filled(area, 0.0, p.card);
    for column in 0..places.columns() {
        let mut rect = Rect::from_x_y_ranges(places.across(column), area.y_range());
        if column > 0 {
            let clear = places.across(0).max;
            rect = rect.intersect(Rect::everything_right_of(clear));
        }
        rect = rect.intersect(area);
        if rect.width() > 1.0 {
            heading(ui, rect, tool, view, column, table);
        }
    }
    let line = Stroke::new(1.0, p.line);
    ui.painter().hline(area.x_range(), area.bottom(), line);
}

fn heading(ui: &Ui, rect: Rect, tool: &mut DataTable, view: &View, column: usize, table: Id) {
    let shown = &view.sheet.columns()[column];
    let id = table.with(("heading", column));
    // An uncertainty goes with its value, and a mark is in no order.
    let name = view.name(column).filter(|_| !shown.is_uncertainty);
    let Some(name) = name else {
        let response = ui.interact(rect, id, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &shown.heading));
        paint(ui, &response, &shown.heading, None);
        return;
    };
    let direction = tool.choices.direction(name);
    let words = match direction {
        Some(Direction::Up) => format!("{}, smallest first", shown.heading),
        Some(Direction::Down) => format!("{}, largest first", shown.heading),
        None => shown.heading.clone(),
    };
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
    paint(ui, &response, &shown.heading, direction);
    let next = match direction {
        None => "Click to put the smallest first.",
        Some(Direction::Up) => "Click to put the largest first.",
        Some(Direction::Down) => "Click for the order of time.",
    };
    let response = response.on_hover_text(format!("{name}. {next}"));
    if response.clicked() {
        tool.choices.turn(name);
        tool.to_top = true;
        ui.ctx().request_repaint();
    }
}

fn paint(ui: &Ui, response: &Response, heading: &str, direction: Option<Direction>) {
    let p = palette(ui);
    let rect = response.rect;
    let painter = ui.painter().with_clip_rect(rect);
    let is_lit = response.sense.senses_click() && (response.hovered() || response.has_focus());
    painter.rect_filled(rect, 0.0, if is_lit { p.button_hovered } else { p.card });
    let ink = if direction.is_some() { p.ink } else { p.weak };
    let words = one_line(ui, heading.to_owned(), rect.width() - PAD, ink);
    let at = pos2(rect.left() + PAD, rect.center().y - 0.5 * words.size().y);
    let end = at.x + words.size().x;
    painter.galley(at, words, ink);
    if let Some(direction) = direction {
        let at = pos2((end + 8.0).min(rect.right() - 6.0), rect.center().y);
        let tip = match direction {
            Direction::Up => -4.0,
            Direction::Down => 4.0,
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
