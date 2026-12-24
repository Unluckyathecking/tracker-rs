//! The table in the place of the graph: its buttons, and what to know about it.

mod grid;
mod head;
mod keys;

use super::remarks::{Headline, say};
use super::screen::Screen;
use super::theme::{is_short, palette};
use crate::model::{Choice, Remark, Session, Sheet, Style, View};
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{
    Button, CentralPanel, Frame, Margin, Panel, PopupCloseBehavior, RichText, ScrollArea, Stroke,
    Ui,
};
use std::rc::Rc;

/// What stays of the table from one moment to the next.
#[derive(Default)]
pub struct Pane {
    pub is_open: bool,
    sheet: Sheet,
    /// How wide the columns of a view have to be.
    widths: Option<(Rc<View>, Vec<f32>)>,
    /// The frame that was last scrolled to.
    followed: Option<usize>,
    /// The lines were put in another order, so show the first.
    to_top: bool,
    /// Text on its way to the clipboard.
    pub to_copy: Option<String>,
}

impl Pane {
    fn copy(&mut self, view: &View, style: Style) {
        self.to_copy = self.sheet.copy(view, style);
    }

    fn widths(&mut self, ui: &Ui, view: &Rc<View>) -> Vec<f32> {
        if let Some((of, widths)) = &self.widths
            && Rc::ptr_eq(of, view)
        {
            return widths.clone();
        }
        let widths = grid::widths(ui, view);
        self.widths = Some((view.clone(), widths.clone()));
        self.followed = None;
        widths
    }
}

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let mut pane = std::mem::take(&mut screen.table);
    let view = pane.sheet.view(session);
    bar(ui, &mut pane, &view);
    let view = pane.sheet.view(session);
    let widths = pane.widths(ui, &view);
    let room = ui.available_height();
    Panel::bottom("notes on the table")
        .frame(Frame::new().inner_margin(Margin {
            top: 3,
            ..Margin::ZERO
        }))
        .show_separator_line(false)
        .show(ui, |ui| {
            notes(ui, session, screen, &view, room);
        });
    CentralPanel::no_frame().show(ui, |ui| {
        if view.lines.is_empty() {
            let why = session.problem().unwrap_or("There are no points yet.");
            ui.label(why);
        } else {
            grid::show(ui, session, &mut pane, &view, &widths, screen.shown());
        }
    });
    screen.table = pane;
}

const NO_POINTS: &str = "There are no points here to copy.";

/// On one line even at 200 %.
fn bar(ui: &mut Ui, pane: &mut Pane, view: &View) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = if is_short(ui) { 2.0 } else { 5.0 };
        if ui.button("Show graph").clicked() {
            pane.is_open = false;
        }
        // Several can be ticked before it closes.
        let stays = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        MenuButton::new("Columns")
            .config(stays.clone())
            .ui(ui, |ui| columns(ui, &mut pane.sheet, &view.choices));
        let selection = pane.sheet.selection();
        let face = match selection.is_some_and(|selection| selection.is_range()) {
            true => "Copy cells",
            false => "Copy table",
        };
        let hint = "Every digit, with each uncertainty in a column of its own.";
        let can_copy = pane.sheet.can_copy(view);
        let button = ui.add_enabled(can_copy, Button::new(face));
        let button = button.on_disabled_hover_text(NO_POINTS);
        if button.on_hover_text(hint).clicked() {
            pane.copy(view, Style::Full);
        }
        MenuButton::new("More").config(stays).ui(ui, |ui| {
            let hint = "Rounded, with ± beside each number. This is for reading, not for sums.";
            let button = ui.add_enabled(can_copy, Button::new("Copy as shown"));
            let button = button.on_disabled_hover_text(NO_POINTS);
            if button.on_hover_text(hint).clicked() {
                pane.copy(view, Style::AsShown);
                ui.close();
            }
            show_boxes(ui);
            let hint = "Tick this if your spreadsheet writes 9,81 and not 9.81.";
            ui.checkbox(&mut pane.sheet.comma, "Copy with decimal commas")
                .on_hover_text(hint);
        });
    });
}

/// Menus hide the edges of what is in them, and so the boxes to tick and which of them
/// has the keyboard.
fn show_boxes(ui: &mut Ui) {
    let p = palette(ui);
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_stroke = Stroke::new(1.0, p.weak);
    widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    widgets.active.bg_stroke = Stroke::new(2.0, p.accent);
}

fn columns(ui: &mut Ui, sheet: &mut Sheet, choices: &[Choice]) {
    show_boxes(ui);
    // The bar always shows, or a list that is cut between two lines looks complete.
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.dormant_handle_opacity = scroll.active_handle_opacity;
    let height = 0.6 * ui.ctx().content_rect().height();
    ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .show(ui, |ui| {
            ui.label(RichText::new("Time is always shown.").small().weak());
            for choice in choices {
                let mut on = choice.is_shown;
                if ui.checkbox(&mut on, &choice.label).changed() {
                    sheet.show_column(&choice.name, on);
                }
            }
        });
}

/// What the uncertainties leave out always shows. The rest is one click away.
fn notes(ui: &mut Ui, session: &mut Session, screen: &mut Screen, view: &View, room: f32) {
    // A short window may have it under the video.
    let is_there = is_short(ui) && session.left_out().is_some();
    if !is_there && !view.lines.is_empty() && !view.not_covered.is_empty() {
        say(ui, &view.not_covered, false);
    }
    let remarks = session.remarks();
    let open = screen.detail == Some(true);
    // Unless the strip above the video has room for it.
    let here = match &screen.headline {
        Some(_) => None,
        None => Headline::new(ui, &remarks, open),
    };
    let headline = screen.headline.as_ref().or(here.as_ref());
    let is_cut = headline.is_some_and(|headline| headline.is_cut);
    if let Some(headline) = here {
        headline.show(ui);
    }
    ui.horizontal_wrapped(|ui| {
        let button = Button::selectable(open, RichText::new("More detail").small());
        if ui.add(button.frame_when_inactive(true)).clicked() {
            screen.detail = Some(!open);
        }
        next_gap(ui, session, view);
    });
    if open {
        let rest = remarks.get(usize::from(!is_cut)..).unwrap_or_default();
        detail(ui, rest, &view.notes, room);
    }
}

fn next_gap(ui: &mut Ui, session: &mut Session, view: &View) {
    let Some(frame) = view.next_gap(session.frame()) else {
        return;
    };
    let button = Button::new(RichText::new("Go to the next gap").small());
    let button = ui.add_enabled(session.is_settled(), button);
    let hint = "A gap is where the object has no point.";
    if button.on_hover_text(hint).clicked() {
        session.pause();
        session.show(frame);
    }
}

fn detail(ui: &mut Ui, remarks: &[Remark], notes: &[String], room: f32) {
    let height = (0.35 * room).max(40.0);
    ScrollArea::vertical()
        .id_salt("more on the table")
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for remark in remarks {
                say(ui, &remark.text, remark.is_warning);
            }
            for note in notes {
                say(ui, note, false);
            }
        });
}
