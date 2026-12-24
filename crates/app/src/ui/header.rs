//! The bar at the top: the steps, undo, and the menu.

use super::dialogs::Dialog;
use super::signs::{self, Sign};
use super::theme::{is_short, on_header, palette, tighten};
use super::toolbox::Toolbox;
use super::widgets::{paint_sign, sign_button};
use crate::NAME;
use crate::model::{Desk, Format, Request, Step};
use eframe::egui::{
    Align, Button, Color32, Frame, Label, Layout, Margin, Panel, Response, RichText, Role, Sense,
    ThemePreference, Ui, WidgetInfo,
    containers::menu::{MenuButton, menu_style},
    vec2,
};

/// Below this width there is room for the steps only.
const ROOMY: f32 = 900.0;

/// Below this one, exporting and the tools move into the menu.
const NARROW: f32 = 600.0;

pub fn show(ui: &mut Ui, desk: &mut Desk, dialog: &mut Option<Dialog>, tools: &mut Toolbox) {
    let frame = Frame::new()
        .fill(palette(ui).header)
        .inner_margin(Margin::symmetric(12, if is_short(ui) { 2 } else { 6 }));
    Panel::top("header")
        .frame(frame)
        .show_separator_line(false)
        .show(ui, |ui| {
            on_header(ui);
            ui.horizontal(|ui| {
                if ui.available_width() > ROOMY || desk.session_mut().is_none() {
                    let name = RichText::new(NAME).size(17.0);
                    ui.label(name.color(palette(ui).header_ink));
                    ui.add_space(14.0);
                }
                if desk.session_mut().is_some() {
                    steps(ui, desk);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    menu(ui, desk, dialog, tools);
                    undo(ui, desk);
                    if !is_narrow(ui) {
                        export(ui, desk);
                        tools_button(ui, desk, dialog, tools);
                    }
                    notice(ui, desk);
                });
            });
        });
}

fn steps(ui: &mut Ui, desk: &mut Desk) {
    ui.spacing_mut().item_spacing.x = 4.0;
    if step(ui, "Video", true, false, true) {
        desk.request(Request::AskWhatToOpen);
    }
    let Some(session) = desk.session_mut() else {
        return;
    };
    for (to, name) in [
        (Step::Length, "Length"),
        (Step::Object, "Object"),
        (Step::Graph, "Graph"),
    ] {
        ui.label(RichText::new("›").color(palette(ui).header_weak));
        let now = session.step() == to;
        if step(ui, name, session.is_done(to), now, session.can_go_to(to)) {
            session.go_to(to);
        }
    }
}

fn step(ui: &mut Ui, name: &str, done: bool, now: bool, can_go: bool) -> bool {
    let p = palette(ui);
    let ink = if now { p.on_now } else { p.header_ink };
    if done && !now {
        ui.add_space(3.0);
        let (room, _) = ui.allocate_exact_size(signs::TICK_ROOM, Sense::hover());
        signs::paint(ui.painter(), Sign::Tick, room.center(), p.now);
    }
    let button = Button::new(RichText::new(name).color(ink))
        .fill(if now { p.now } else { Color32::TRANSPARENT })
        .selected(now);
    // The step in hand has nowhere to go, but is not greyed out.
    let response = ui.add_enabled(can_go || now, button);
    let said = match (now, done) {
        (true, _) => format!("Step: {name}, now"),
        (false, true) => format!("Step: {name}, done"),
        (false, false) => format!("Step: {name}"),
    };
    response.widget_info(|| WidgetInfo::selected(Role::Button, can_go || now, now, &said));
    response.clicked()
}

fn undo(ui: &mut Ui, desk: &mut Desk) {
    let Some(session) = desk.session_mut() else {
        return;
    };
    ui.spacing_mut().item_spacing.x = 2.0;
    let hint = |verb: &str, what: Option<&str>| match what {
        Some(what) => format!("{verb}: {what}"),
        None => format!("Nothing to {}", verb.to_lowercase()),
    };
    // From the right, so redo comes first.
    let what = session.can_redo();
    if sign_button(ui, what.is_some(), Sign::Redo, "Redo", &hint("Redo", what)).clicked() {
        session.redo();
    }
    let what = session.can_undo();
    if sign_button(ui, what.is_some(), Sign::Undo, "Undo", &hint("Undo", what)).clicked() {
        session.undo();
    }
}

fn tools_button(ui: &mut Ui, desk: &mut Desk, dialog: &mut Option<Dialog>, tools: &mut Toolbox) {
    if desk.session_mut().is_none() {
        return;
    }
    let button = ui.button("Tools");
    if button.on_hover_text("Find a tool by its name.").clicked() {
        tools.open();
        *dialog = Some(Dialog::Tools);
    }
}

fn notice(ui: &mut Ui, desk: &Desk) {
    if let Some(notice) = &desk.notice {
        let text = RichText::new(notice).small().color(palette(ui).header_weak);
        ui.add(Label::new(text).truncate());
    }
}

/// A button that opens a list.
fn list(ui: &mut Ui, button: Button<'_>, items: impl FnOnce(&mut Ui)) -> Response {
    // Reset what `on_header` changed, inside the list.
    let style = ui.ctx().style_of(ui.ctx().theme());
    let (response, _) = MenuButton::from_button(button).ui(ui, |ui| {
        ui.set_style(style);
        let has_keyboard = ui.visuals().widgets.active.bg_stroke;
        menu_style(ui.style_mut());
        ui.visuals_mut().widgets.active.bg_stroke = has_keyboard;
        ui.spacing_mut().button_padding = vec2(10.0, 4.0);
        // Or the menu is higher than the smallest window.
        if is_short(ui) {
            tighten(ui);
        }
        ui.set_min_width(210.0);
        items(ui);
    });
    response
}

fn is_narrow(ui: &Ui) -> bool {
    ui.ctx().content_rect().width() < NARROW
}

/// Every way to take the results out.
fn export(ui: &mut Ui, desk: &mut Desk) {
    let Some(session) = desk.session_mut() else {
        return;
    };
    let ready = session.can_export();
    ui.add_space(6.0);
    let items = |ui: &mut Ui| export_items(ui, desk);
    let button = |ui: &mut Ui| list(ui, Button::new("Export"), items);
    let response = ui.add_enabled_ui(ready, button).inner;
    response
        .on_hover_text("Take the table or the graph to another program")
        .on_disabled_hover_text("There is nothing to export until the object has been tracked");
}

fn export_items(ui: &mut Ui, desk: &mut Desk) {
    let Some(session) = desk.session() else {
        return;
    };
    let has_graph = session.has_graph();
    if ui.button("Copy for a spreadsheet").clicked() {
        let text = session.text_to_paste();
        desk.copy(text);
    }
    for format in Format::ALL {
        if format == Format::Png {
            ui.separator();
        }
        let item = Button::new(format!("{}…", format.name()));
        let item = ui.add_enabled(has_graph || !format.is_picture(), item);
        if item.clicked() {
            desk.request(Request::AskWhereToExport(format));
        }
    }
}

fn menu(ui: &mut Ui, desk: &mut Desk, dialog: &mut Option<Dialog>, tools: &mut Toolbox) {
    let button = Button::new("").min_size(ui.spacing().interact_size);
    let response = list(ui, button, |ui| {
        files(ui, desk);
        if is_narrow(ui) {
            let ready = desk.session_mut().is_some_and(|s| s.can_export());
            ui.add_enabled_ui(ready, |ui| {
                ui.menu_button("Export", |ui| export_items(ui, desk));
            });
            tools_button(ui, desk, dialog, tools);
        }
        ui.separator();
        look(ui);
        ui.separator();
        if ui.button("Keyboard shortcuts").clicked() {
            *dialog = Some(Dialog::Keys);
        }
        if ui.button(format!("About {NAME}")).clicked() {
            *dialog = Some(Dialog::About);
        }
    });
    paint_sign(ui, &response, Sign::Menu);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Menu"));
    response.on_hover_text("Menu");
}

fn files(ui: &mut Ui, desk: &mut Desk) {
    if ui.button("Open a video or project…").clicked() {
        desk.request(Request::AskWhatToOpen);
    }
    if ui.button("Open the sample clip").clicked() {
        desk.open_sample();
    }
    let open = desk.session_mut().is_some();
    if ui.add_enabled(open, Button::new("Save project")).clicked() {
        desk.save();
    }
    if ui
        .add_enabled(open, Button::new("Save project as…"))
        .clicked()
    {
        desk.request(Request::AskWhereToSave);
    }
}

fn look(ui: &mut Ui) {
    let mut look = ui.ctx().options(|o| o.theme_preference);
    let before = look;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut look, ThemePreference::System, "Auto");
        ui.selectable_value(&mut look, ThemePreference::Light, "Light");
        ui.selectable_value(&mut look, ThemePreference::Dark, "Dark");
    });
    if look != before {
        ui.ctx().set_theme(look);
    }
}
