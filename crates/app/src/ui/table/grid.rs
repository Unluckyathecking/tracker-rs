//! The lines of the table, and what the pointer and the keys do there.

use super::{Pane, head};
use crate::model::{Cell, Line, Session, Style, View};
use crate::ui::theme::{is_short, palette};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, Event, EventFilter, FontId, Galley, Id, Key, Modifiers, Pos2, Rangef, Rect, Response,
    Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use std::sync::Arc;
use tracker_core::table::Decimal;

pub const FONT: f32 = 13.0;
/// Between the edge of a cell and its text.
pub const PAD: f32 = 9.0;

/// Wider than this, a cell is cut short and says the rest when pointed at.
const WIDEST: f32 = 250.0;

/// Rows looked at to choose the widths. There may be a hundred thousand.
const SAMPLES: usize = 200;

/// Where the cells are on the screen.
pub struct Places<'a> {
    /// The left edge of each column, before scrolling, and the end of the last.
    edges: &'a [f32],
    /// Where the first line begins, and the first column would without staying in sight.
    origin: Pos2,
    /// The part of the lines that is in sight.
    seen: Rect,
    row: f32,
}

impl Places<'_> {
    pub fn columns(&self) -> usize {
        self.edges.len() - 1
    }

    /// Time stays in sight at the left.
    pub fn across(&self, column: usize) -> Rangef {
        let left = if column == 0 {
            self.seen.left()
        } else {
            self.origin.x + self.edges[column]
        };
        Rangef::new(left, left + self.edges[column + 1] - self.edges[column])
    }

    fn down(&self, line: usize) -> Rangef {
        let top = self.origin.y + line as f32 * self.row;
        Rangef::new(top, top + self.row)
    }

    fn cell(&self, cell: Cell) -> Rect {
        Rect::from_x_y_ranges(self.across(cell.column), self.down(cell.line))
    }

    /// The cell at a place or nearest to it, where there are this many lines.
    fn nearest(&self, at: Pos2, lines: usize) -> Cell {
        let line = ((at.y - self.origin.y) / self.row).max(0.0) as usize;
        let column = if at.x < self.across(0).max {
            0
        } else {
            let x = at.x - self.origin.x;
            self.edges.partition_point(|edge| *edge <= x).max(1) - 1
        };
        Cell {
            line: line.min(lines - 1),
            column: column.min(self.columns() - 1),
        }
    }
}

/// Text on one line, cut short with dots if it is wider than this.
pub fn one_line(ui: &Ui, text: String, width: f32, size: f32, ink: Color32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text, FontId::proportional(size), ink);
    job.wrap = TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

fn words(view: &View, row: usize, column: usize) -> String {
    let text = view.text(row, column, Decimal::Point);
    if column == 0 && view.table.is_left_out(row) {
        format!("{text}, left out")
    } else {
        text
    }
}

/// Wide enough for the headings and most of the cells.
pub fn widths(ui: &Ui, view: &View) -> Vec<f32> {
    let width = |text: String| {
        one_line(ui, text, WIDEST, FONT, Color32::PLACEHOLDER)
            .size()
            .x
    };
    let every = view.table.rows() / SAMPLES + 1;
    let columns = 0..view.table.columns().len();
    let widths = columns.map(|column| {
        let rows = (0..view.table.rows()).step_by(every);
        let longest = rows
            .map(|row| words(view, row, column))
            .max_by_key(|text| text.chars().count());
        let cells = longest.map_or(0.0, width);
        let heading = width(view.heading(column)) + head::SIGN;
        let marked = match column == 0 && view.table.any_left_out() {
            true => width(format!("{}, left out", view.text(0, 0, Decimal::Point))),
            false => 0.0,
        };
        // Digits are not all as wide as each other.
        cells.max(heading).max(marked) + 2.0 * PAD + 4.0
    });
    widths.collect()
}

/// `shown` is the frame of the picture beside the table.
pub fn show(
    ui: &mut Ui,
    session: &mut Session,
    pane: &mut Pane,
    view: &View,
    widths: &[f32],
    shown: Option<usize>,
) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let row = if is_short(ui) { 20.0 } else { 24.0 };
    let room = ui.available_width();
    let (area, _) = ui.allocate_exact_size(vec2(room, row + 4.0), Sense::hover());
    let stretch = (room / widths.iter().sum::<f32>()).max(1.0);
    let edges = widths.iter().scan(0.0, |end, width| {
        *end += width * stretch;
        Some(*end)
    });
    let edges: Vec<f32> = [0.0].into_iter().chain(edges).collect();
    let id = Id::unique("table");
    let now = shown.and_then(|frame| view.line_of(frame));
    let lines = ScrollArea::both().auto_shrink(false);
    let lines = lines.show_viewport(ui, |ui, viewport| {
        let size = vec2(edges[edges.len() - 1], view.lines.len() as f32 * row);
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let places = Places {
            edges: &edges,
            origin: all.min,
            seen: viewport.translate(all.min.to_vec2()),
            row,
        };
        let table = body(ui, id, pane, view, &places, now);
        point(ui, &table, session, pane, view, &places);
        keys(ui, &table, session, pane, view, &places, now);
        follow(ui, session, pane, view, &places);
        explain(ui, table, view, &places);
        places
    });
    head::show(ui, area, pane, view, &lines.inner, id);
}

/// Draw what is in sight. The whole of it takes the pointer and the keyboard.
fn body(
    ui: &Ui,
    id: Id,
    pane: &Pane,
    view: &View,
    places: &Places<'_>,
    now: Option<usize>,
) -> Response {
    let seen = places.seen;
    let above = ((seen.top() - places.origin.y) / places.row).max(0.0) as usize;
    let below = ((seen.bottom() - places.origin.y) / places.row).ceil() as usize;
    for line in above..below.min(view.lines.len()) {
        let rect = Rect::from_x_y_ranges(seen.x_range(), places.down(line));
        let is_now = now == Some(line);
        let node = ui.interact(rect.intersect(seen), id.with(line), Sense::hover());
        node.widget_info(|| WidgetInfo::selected(Role::Row, true, is_now, view.words(line)));
        paint_line(ui, rect, pane, view, places, line, is_now);
    }
    // A finger scrolls instead.
    let by_touch = ui.input(|i| i.has_touch_screen());
    let sense = if by_touch {
        Sense::click()
    } else {
        Sense::click_and_drag()
    };
    let table = ui.interact(seen, id, sense);
    let at = pane.sheet.selection().map(|selection| selection.to);
    table.widget_info(|| WidgetInfo::labeled(Role::Table, true, name(view, at)));
    if table.has_focus() {
        let ring = Stroke::new(2.0, palette(ui).accent);
        let painter = ui.painter();
        painter.rect_stroke(seen, 2.0, ring, StrokeKind::Inside);
    }
    table
}

/// For a screen reader, with the cell that the keyboard is at.
fn name(view: &View, at: Option<Cell>) -> String {
    let all = format!("Table of {} points", view.table.rows());
    let Some(at) = at else {
        return all;
    };
    let cell = match view.lines.get(at.line) {
        Some(Line::Row(row)) => {
            let text = words(view, *row, at.column);
            let why = view.why_empty(*row, at.column).unwrap_or_default();
            format!("{}: {text}{why}", view.heading(at.column))
        }
        _ => view.words(at.line),
    };
    format!("{all}. {cell}")
}

fn paint_line(
    ui: &Ui,
    rect: Rect,
    pane: &Pane,
    view: &View,
    places: &Places<'_>,
    line: usize,
    is_now: bool,
) {
    let p = palette(ui);
    let painter = ui
        .painter()
        .with_clip_rect(places.seen.intersect(ui.clip_rect()));
    let selection = pane.sheet.selection();
    let row = match view.lines[line] {
        Line::Row(row) => Some(row),
        Line::Gap(_) => None,
    };
    let left_out = row.is_some_and(|row| view.table.is_left_out(row));
    let ink = if left_out { p.weak } else { p.ink };
    // Time comes last, as the others go behind it.
    for column in (0..places.columns()).rev() {
        let cell = places.cell(Cell { line, column });
        if !cell.intersects(places.seen) {
            continue;
        }
        painter.rect_filled(cell, 0.0, p.panel);
        if is_now {
            painter.rect_filled(cell, 0.0, p.now.gamma_multiply(0.28));
        }
        let is_in =
            |s: crate::model::Selection| s.lines().contains(&line) && s.columns().contains(&column);
        if selection.is_some_and(is_in) {
            painter.rect_filled(cell, 0.0, p.accent.gamma_multiply(0.25));
        }
        if let Some(row) = row {
            let text = one_line(ui, words(view, row, column), cell.width() - PAD, FONT, ink);
            let at = pos2(cell.left() + PAD, cell.center().y - 0.5 * text.size().y);
            painter.galley(at, text, ink);
        }
    }
    if row.is_none() {
        let text = one_line(ui, view.words(line), rect.width() - PAD, FONT, p.on_alert);
        let at = pos2(rect.left() + PAD, rect.center().y - 0.5 * text.size().y);
        painter.galley(at, text, p.on_alert);
    }
    painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.line));
    if is_now {
        // Told apart without its colour too.
        let bar = Rect::from_min_size(rect.min, vec2(4.0, rect.height()));
        painter.rect_filled(bar, 0.0, p.ink);
    }
}

fn go_to(session: &mut Session, view: &View, line: usize) {
    if session.is_settled()
        && let Some(frame) = view.frame(line)
    {
        session.pause();
        session.show(frame);
    }
}

fn point(
    ui: &Ui,
    table: &Response,
    session: &mut Session,
    pane: &mut Pane,
    view: &View,
    places: &Places<'_>,
) {
    let lines = view.lines.len();
    let (shift, start) = ui.input(|i| (i.modifiers.shift, i.pointer.press_origin()));
    if table.drag_started() {
        table.request_focus();
        if let Some(start) = start.filter(|_| !shift) {
            pane.sheet.select(places.nearest(start, lines));
        }
    }
    let Some(at) = table.interact_pointer_pos() else {
        return;
    };
    let cell = places.nearest(at, lines);
    if table.dragged() {
        pane.sheet.extend(cell);
        ui.scroll_to_rect(places.cell(cell), None);
    } else if table.double_clicked() {
        pane.sheet.select_all(view);
    } else if table.clicked() {
        table.request_focus();
        if at.y >= places.down(lines - 1).max {
            pane.sheet.select_none();
        } else if shift {
            pane.sheet.extend(cell);
        } else {
            pane.sheet.select(cell);
            go_to(session, view, cell.line);
        }
    }
}

fn keys(
    ui: &Ui,
    table: &Response,
    session: &mut Session,
    pane: &mut Pane,
    view: &View,
    places: &Places<'_>,
    now: Option<usize>,
) {
    if !table.has_focus() || ui.memory(|m| m.top_modal_layer().is_some()) {
        return;
    }
    // Escape first puts a tool away, then selects nothing, then leaves the table.
    let clears = pane.sheet.selection().is_some() && session.in_hand().is_none();
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        escape: clears,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(table.id, filter));
    let pressed = |held, key| ui.input_mut(|i| i.consume_key(held, key));
    if clears && pressed(Modifiers::NONE, Key::Escape) {
        pane.sheet.select_none();
    }
    if pressed(Modifiers::COMMAND, Key::A) {
        pane.sheet.select_all(view);
    }
    if ui.input(|i| i.events.contains(&Event::Copy)) {
        pane.copy(ui, view, Style::Full);
    }
    let start = Cell {
        line: now.unwrap_or(0),
        column: 0,
    };
    let from = pane
        .sheet
        .selection()
        .map_or(start, |selection| selection.to);
    let page = (places.seen.height() / places.row).max(2.0) as isize - 1;
    let Some((to, extend)) = moved(ui, from, view.last(), page) else {
        return;
    };
    if extend {
        pane.sheet.extend(to);
    } else {
        pane.sheet.select(to);
        go_to(session, view, to.line);
    }
    // Time covers what is behind it.
    let mut cell = places.cell(to);
    if to.column > 0 {
        cell.min.x -= places.across(0).span();
    }
    ui.scroll_to_rect(cell, None);
}

/// Where the keys go from a cell, and whether Shift was held.
fn moved(ui: &Ui, from: Cell, last: Cell, page: isize) -> Option<(Cell, bool)> {
    let end = isize::MAX;
    let keys = [
        (Key::ArrowUp, -1, 0),
        (Key::ArrowDown, 1, 0),
        (Key::ArrowLeft, 0, -1),
        (Key::ArrowRight, 0, 1),
        (Key::PageUp, -page, 0),
        (Key::PageDown, page, 0),
        (Key::Home, -end, 0),
        (Key::End, end, 0),
    ];
    let mut to = None;
    for (key, lines, columns) in keys {
        for held in [Modifiers::SHIFT, Modifiers::NONE] {
            for _ in 0..ui.input_mut(|i| i.count_and_consume_key(held, key)) {
                let at = to.map_or(from, |(cell, _)| cell);
                let line = at.line.saturating_add_signed(lines).min(last.line);
                let column = at.column.saturating_add_signed(columns).min(last.column);
                to = Some((Cell { line, column }, held == Modifiers::SHIFT));
            }
        }
    }
    to
}

/// Keep the line of the frame on show in sight when it changes.
fn follow(ui: &Ui, session: &Session, pane: &mut Pane, view: &View, places: &Places<'_>) {
    let frame = session.frame();
    if pane.followed == Some(frame) {
        return;
    }
    pane.followed = Some(frame);
    if let Some(line) = view.line_of(frame) {
        let across = places.seen.x_range();
        ui.scroll_to_rect(Rect::from_x_y_ranges(across, places.down(line)), None);
    }
}

/// Why a cell is empty, or the whole of one that is cut short.
fn explain(ui: &Ui, table: Response, view: &View, places: &Places<'_>) {
    let Some(at) = table.hover_pos().filter(|_| !table.dragged()) else {
        return;
    };
    let cell = places.nearest(at, view.lines.len());
    if at.y >= places.down(cell.line).max {
        return;
    }
    let Line::Row(row) = view.lines[cell.line] else {
        return;
    };
    let text = words(view, row, cell.column);
    let room = places.across(cell.column).span() - PAD;
    if let Some(why) = view.why_empty(row, cell.column) {
        table.on_hover_text_at_pointer(why);
    } else if one_line(ui, text.clone(), room, FONT, Color32::PLACEHOLDER).elided {
        table.on_hover_text_at_pointer(text);
    }
}
