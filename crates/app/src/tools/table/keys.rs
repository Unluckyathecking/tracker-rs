//! What the keys do in the table. Escape closes it, as it does every tool.

use super::grid::{Places, go_to};
use super::{DataTable, model::View};
use crate::model::Session;
use eframe::egui::{Event, EventFilter, Key, Modifiers, Rect, Response, Ui};

pub fn act(
    ui: &Ui,
    table: &Response,
    session: &mut Session,
    tool: &mut DataTable,
    view: &View,
    places: &Places<'_>,
) {
    if !table.has_focus() || ui.memory(|m| m.top_modal_layer().is_some()) {
        return;
    }
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(table.id, filter));
    if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
        tool.choices.choose_all(view);
    }
    if ui.input(|i| i.events.contains(&Event::Copy)) {
        tool.copy(ui, view, None);
    }
    sideways(ui, places);
    let chosen = tool.choices.chosen().map(|chosen| chosen.to);
    let from = chosen.or_else(|| view.row_of(session.frame()));
    let Some((to, extend)) = moved(ui, from, view, places.page()) else {
        return;
    };
    if extend {
        if let Some(from) = from.filter(|_| chosen.is_none()) {
            tool.choices.choose(from);
        }
        tool.choices.extend(to);
    } else {
        tool.choices.choose(to);
        go_to(session, view, to);
    }
    let rect = Rect::from_x_y_ranges(places.seen.x_range(), places.down(to));
    ui.scroll_to_rect(rect, None);
}

/// Bring the next column at one side into sight.
fn sideways(ui: &Ui, places: &Places<'_>) {
    let pressed = |key| ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, key)) > 0;
    let (left, right) = (pressed(Key::ArrowLeft), pressed(Key::ArrowRight));
    // The first column covers what is behind it.
    let (from, to) = (places.across(0).max, places.seen.right());
    let mut columns = 1..places.columns();
    let across = |column: usize| places.across(column);
    let next = if right {
        columns.find(|column| across(*column).max > to + 1.0)
    } else if left {
        columns.rfind(|column| across(*column).min < from - 1.0)
    } else {
        None
    };
    if let Some(column) = next {
        let mut across = across(column);
        across.min -= places.across(0).span();
        ui.scroll_to_rect(Rect::from_x_y_ranges(across, places.seen.y_range()), None);
    }
}

/// Where the keys go from a row, and whether Shift was held. From none they go to the
/// first or the last.
fn moved(ui: &Ui, from: Option<usize>, view: &View, page: isize) -> Option<(usize, bool)> {
    let last = view.last()?;
    let end = isize::MAX;
    let keys = [
        (Key::ArrowUp, -1),
        (Key::ArrowDown, 1),
        (Key::PageUp, -page),
        (Key::PageDown, page),
        (Key::Home, -end),
        (Key::End, end),
    ];
    let mut at = from;
    let mut extend = None;
    for (key, by) in keys {
        for held in [Modifiers::SHIFT, Modifiers::NONE] {
            for _ in 0..ui.input_mut(|i| i.count_and_consume_key(held, key)) {
                at = Some(at.map_or(0, |row| row.saturating_add_signed(by).min(last)));
                if from.is_none() && key == Key::End {
                    at = Some(last);
                }
                extend = Some(held == Modifiers::SHIFT);
            }
        }
    }
    at.zip(extend)
}
