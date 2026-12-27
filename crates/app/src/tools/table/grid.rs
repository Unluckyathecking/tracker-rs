//! The rows of the table, and what the pointer does there. Only those in sight are drawn.

use super::{DataTable, head, keys, model::View};
use crate::model::Session;
use crate::ui::is_covered;
use crate::ui::theme::{is_short, palette};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, FontId, Galley, Id, Painter, Pos2, Rangef, Rect, Response, Role, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use std::sync::Arc;

pub const FONT: f32 = 13.0;
/// Between the edge of a cell and its text.
pub const PAD: f32 = 8.0;

/// Wider than this, a cell is cut short and says the rest when pointed at.
const WIDEST: f32 = 250.0;

/// Rows looked at to choose the widths. There may be a hundred thousand.
const SAMPLES: usize = 200;

/// Where the cells are on the screen.
pub struct Places<'a> {
    /// The left edge of each column, before scrolling, and the end of the last.
    edges: &'a [f32],
    /// Where the first row begins, and the first column would without staying in sight.
    origin: Pos2,
    /// The part of the rows that is in sight.
    pub seen: Rect,
    row: f32,
}

impl Places<'_> {
    pub fn columns(&self) -> usize {
        self.edges.len() - 1
    }

    /// The first column stays in sight at the left.
    pub fn across(&self, column: usize) -> Rangef {
        let left = if column == 0 {
            self.seen.left()
        } else {
            self.origin.x + self.edges[column]
        };
        Rangef::new(left, left + self.edges[column + 1] - self.edges[column])
    }

    pub fn down(&self, row: usize) -> Rangef {
        let top = self.origin.y + row as f32 * self.row;
        Rangef::new(top, top + self.row)
    }

    /// How many rows to go on at once.
    pub fn page(&self) -> isize {
        (self.seen.height() / self.row).max(2.0) as isize - 1
    }

    /// Bring a column into sight. The first one covers what is behind it.
    pub fn show_column(&self, ui: &Ui, column: usize) {
        let there = Rect::from_x_y_ranges(self.around(column), self.seen.y_range());
        ui.scroll_to_rect(there, None);
    }

    /// What has to be in sight for a column to be.
    fn around(&self, column: usize) -> Rangef {
        let mut across = self.across(column);
        across.min -= self.across(0).span();
        across
    }

    /// The column at a place, or nearest to it.
    fn column_at(&self, x: f32) -> usize {
        if x < self.across(0).max {
            return 0;
        }
        let x = x - self.origin.x;
        let column = self.edges.partition_point(|edge| *edge <= x).max(1) - 1;
        column.min(self.columns() - 1)
    }

    /// The row at a place, or nearest to it if there are this many.
    fn row_at(&self, y: f32, rows: usize) -> usize {
        let row = ((y - self.origin.y) / self.row).max(0.0) as usize;
        row.min(rows - 1)
    }
}

/// Text on one line, cut short with dots if it is wider than this.
pub fn one_line(ui: &Ui, text: String, width: f32, ink: Color32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text, FontId::proportional(FONT), ink);
    job.wrap = TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

/// Wide enough for the headings and most of the cells.
pub fn widths(ui: &Ui, view: &View) -> Vec<f32> {
    let width = |text: String| one_line(ui, text, WIDEST, Color32::PLACEHOLDER).size().x;
    let every = view.rows() / SAMPLES + 1;
    let columns = view.sheet.columns().iter().map(|column| {
        let last = view.last().into_iter();
        let rows = (0..view.rows()).step_by(every).chain(last);
        let longest = rows
            .map(|row| column.shown(row))
            .max_by_key(|text| text.chars().count());
        let cells = longest.map_or(0.0, width);
        let heading = width(column.heading.clone()) + head::SIGN;
        // Digits are not all as wide as each other.
        cells.max(heading) + 2.0 * PAD + 2.0
    });
    columns.collect()
}

pub fn show(
    ui: &mut Ui,
    session: &mut Session,
    tool: &mut DataTable,
    view: &View,
    widths: &[f32],
    height: f32,
) {
    let room = vec2(ui.available_width(), height);
    let (whole, _) = ui.allocate_exact_size(room, Sense::hover());
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(whole));
    ui.spacing_mut().item_spacing.y = 0.0;
    let row = if is_short(ui) { 20.0 } else { 24.0 };
    let (area, _) = ui.allocate_exact_size(vec2(room.x, row + 2.0), Sense::hover());
    let stretch = (room.x / widths.iter().sum::<f32>()).max(1.0);
    let edges = widths.iter().scan(0.0, |end, width| {
        *end += width * stretch;
        Some(*end)
    });
    let edges: Vec<f32> = [0.0].into_iter().chain(edges).collect();
    let id = Id::unique("rows of the data table");
    let rows = ScrollArea::both()
        .auto_shrink(false)
        .max_height(height - area.height());
    let rows = rows.show_viewport(ui, |ui, viewport| {
        let size = vec2(edges[edges.len() - 1], view.rows() as f32 * row);
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let places = Places {
            edges: &edges,
            origin: all.min,
            seen: viewport.translate(all.min.to_vec2()),
            row,
        };
        let table = body(ui, id, tool, view, &places, view.row_of(session.frame()));
        point(ui, &table, session, tool, view, &places);
        keys::act(ui, &table, session, tool, view, &places);
        follow(ui, session, tool, view, &places);
        explain(ui, table, view, &places);
        places
    });
    head::show(ui, area, tool, view, &rows.inner, id);
}

/// Draw what is in sight. The whole of it takes the pointer and the keyboard.
fn body(
    ui: &Ui,
    id: Id,
    tool: &mut DataTable,
    view: &View,
    places: &Places<'_>,
    now: Option<usize>,
) -> Response {
    let seen = places.seen;
    let above = ((seen.top() - places.origin.y) / places.row).max(0.0) as usize;
    let below = ((seen.bottom() - places.origin.y) / places.row).ceil() as usize;
    for row in above..below.min(view.rows()) {
        let rect = Rect::from_x_y_ranges(seen.x_range(), places.down(row));
        let is_now = now == Some(row);
        // Not of the number alone, as the text beside the pointer gets such a name.
        let node = ui.interact(rect.intersect(seen), id.with(("row", row)), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Row, true, view.words(row)));
        ui.ctx()
            .accesskit_node_builder(node.id, |node| node.set_selected(is_now));
        let is_chosen = tool.choices.is_chosen(row);
        paint_row(ui, view, places, row, is_now, is_chosen);
    }
    // A finger scrolls instead.
    let sense = match ui.input(|i| i.has_touch_screen()) {
        true => Sense::click(),
        false => Sense::click_and_drag(),
    };
    let table = ui.interact(seen, id, sense);
    let at = tool.choices.chosen().map(|chosen| chosen.to).or(now);
    table.widget_info(|| WidgetInfo::labeled(Role::Table, true, name(view, at)));
    // A form that has just closed keeps the keyboard for one more frame.
    // One that has just opened is not yet known to be in front.
    if tool.edits.is_open() || is_covered(ui.ctx()) {
        ui.ctx().request_repaint();
    } else if std::mem::take(&mut tool.is_new) {
        table.request_focus();
    }
    if table.has_focus() {
        let ring = Stroke::new(2.0, palette(ui).accent);
        ui.painter()
            .rect_stroke(seen, 2.0, ring, StrokeKind::Inside);
    }
    table
}

/// For a screen reader, with the row that the keyboard is at.
fn name(view: &View, at: Option<usize>) -> String {
    let all = format!("Data table of {} rows", view.rows());
    match at {
        Some(row) => format!("{all}. {}", view.words(row)),
        None => all,
    }
}

fn paint_row(ui: &Ui, view: &View, places: &Places<'_>, row: usize, is_now: bool, is_chosen: bool) {
    let p = palette(ui);
    let down = places.down(row);
    let ground = if view.is_to_check(row) {
        p.alert
    } else {
        p.panel
    };
    let ink = if view.is_left_out(row) { p.weak } else { p.ink };
    let painter = ui
        .painter()
        .with_clip_rect(places.seen.intersect(ui.clip_rect()));
    // The first comes last, as the others go behind it.
    for column in (0..places.columns()).rev() {
        let cell = Rect::from_x_y_ranges(places.across(column), down);
        if !cell.intersects(places.seen) {
            continue;
        }
        painter.rect_filled(cell, 0.0, ground);
        if is_now {
            painter.rect_filled(cell, 0.0, p.now.gamma_multiply(0.28));
        }
        if is_chosen {
            painter.rect_filled(cell, 0.0, p.accent.gamma_multiply(0.25));
        }
        let text = view.sheet.columns()[column].shown(row);
        write(ui, &painter, cell, text, ink);
    }
    let line = Rect::from_x_y_ranges(places.seen.x_range(), down);
    painter.hline(line.x_range(), line.bottom(), Stroke::new(1.0, p.line));
    if is_now {
        // Told apart without its colour too.
        let bar = Rect::from_min_size(line.min, vec2(4.0, line.height()));
        painter.rect_filled(bar, 0.0, p.ink);
    }
}

fn write(ui: &Ui, painter: &Painter, cell: Rect, text: String, ink: Color32) {
    let text = one_line(ui, text, cell.width() - PAD, ink);
    let at = pos2(cell.left() + PAD, cell.center().y - 0.5 * text.size().y);
    painter.galley(at, text, ink);
}

pub fn go_to(session: &mut Session, view: &View, row: usize) {
    if session.is_settled()
        && let Some(frame) = view.frame(row)
    {
        session.pause();
        session.show(frame);
    }
}

fn point(
    ui: &Ui,
    table: &Response,
    session: &mut Session,
    tool: &mut DataTable,
    view: &View,
    places: &Places<'_>,
) {
    let rows = view.rows();
    let (held, start) = ui.input(|i| (i.modifiers, i.pointer.press_origin()));
    let shift = held.shift;
    if table.drag_started() {
        table.request_focus();
        if let Some(start) = start.filter(|_| !shift) {
            let row = places.row_at(start.y, rows);
            if held.command {
                tool.choices.go_to(row);
            } else {
                tool.choices.choose(row);
            }
        }
    }
    let Some(at) = table.interact_pointer_pos() else {
        return;
    };
    let row = places.row_at(at.y, rows);
    if table.dragged() {
        tool.choices.extend(row);
        let down = Rect::from_x_y_ranges(places.seen.x_range(), places.down(row));
        ui.scroll_to_rect(down, None);
    } else if table.clicked() {
        table.request_focus();
        if at.y >= places.down(rows - 1).max {
            tool.choices.choose_none();
        } else if shift {
            tool.choices.extend(row);
        } else if held.command {
            tool.choices.toggle(row);
            go_to(session, view, row);
        } else {
            tool.choices.choose(row);
            go_to(session, view, row);
        }
    }
}

/// Keep the row of the frame on show in sight when it changes. After sorting, the first
/// row is what was asked for.
fn follow(ui: &Ui, session: &Session, tool: &mut DataTable, view: &View, places: &Places<'_>) {
    let frame = session.frame();
    let to_top = std::mem::take(&mut tool.to_top);
    let to_note = std::mem::take(&mut tool.to_note);
    let note = view.notes().filter(|_| to_note);
    if tool.followed == Some(frame) && !to_top && note.is_none() {
        return;
    }
    tool.followed = Some(frame);
    let row = if to_top { Some(0) } else { view.row_of(frame) };
    // Both ways at once, as only the last call of a drawing counts.
    let across = note.map_or(places.seen.x_range(), |column| places.around(column));
    let down = row.map_or(places.seen.y_range(), |row| places.down(row));
    ui.scroll_to_rect(Rect::from_x_y_ranges(across, down), None);
}

/// The number with every digit, or the whole of a cell that is cut short.
fn explain(ui: &Ui, table: Response, view: &View, places: &Places<'_>) {
    let Some(at) = table.hover_pos().filter(|_| !table.dragged()) else {
        return;
    };
    let row = places.row_at(at.y, view.rows());
    if at.y >= places.down(row).max {
        return;
    }
    let column = places.column_at(at.x);
    let cell = &view.sheet.columns()[column];
    let (shown, full) = (cell.shown(row), cell.full(row));
    let room = places.across(column).span() - PAD;
    let is_cut = one_line(ui, shown.clone(), room, Color32::PLACEHOLDER).elided;
    if is_cut || shown != full {
        table.on_hover_text_at_pointer(format!("{}: {full}", cell.heading));
    }
}
