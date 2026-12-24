//! What the keys do in the table.

use super::Pane;
use super::grid::{Places, go_to};
use crate::model::{Cell, Session, Style, View};
use eframe::egui::{Event, EventFilter, Key, Modifiers, Response, Ui};

pub fn act(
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
    shortcuts(ui, table, session, pane, view);
    let start = Cell {
        line: now.unwrap_or(0),
        column: 0,
    };
    let from = pane
        .sheet
        .selection()
        .map_or(start, |selection| selection.to);
    let page = places.page();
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

fn shortcuts(ui: &Ui, table: &Response, session: &Session, pane: &mut Pane, view: &View) {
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
        pane.copy(view, Style::Full);
    }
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
