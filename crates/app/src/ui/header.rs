//! The bar at the top: the steps, undo, and the menu.

use super::dialogs::Dialog;
use super::save_graph;
use super::signs::{self, Sign};
use super::theme::{is_short, on_header, palette, tighten};
use super::toolbox::Toolbox;
use super::widgets::{paint_sign, sign_button};
use crate::NAME;
use crate::model::{Desk, Request, Step};
use eframe::egui::{
    Align, Align2, Area, Button, Checkbox, Color32, Frame, Id, Label, Layout, Margin, Order, Panel,
    RichText, Role, Sense, ThemePreference, Ui, WidgetInfo,
    containers::menu::{MenuButton, menu_style},
    vec2,
};
use std::time::Duration;
use tracker_core::export::FORMATS;

/// Below this width there is room for the steps only.
const ROOMY: f32 = 900.0;

/// Below this width the names on the buttons need all the room there is.
const NARROW: f32 = 560.0;

pub fn show(ui: &mut Ui, desk: &mut Desk, dialog: &mut Option<Dialog>, tools: &mut Toolbox) {
    let frame = Frame::new()
        .fill(palette(ui).header)
        .inner_margin(Margin::symmetric(12, if is_short(ui) { 2 } else { 6 }));
    Panel::top("header")
        .frame(frame)
        .show_separator_line(false)
        .show(ui, |ui| {
            on_header(ui);
            if ui.available_width() < NARROW {
                // Or the buttons on the right would cover the last step.
                ui.spacing_mut().button_padding.x = 4.0;
            }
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
                    if desk.session_mut().is_some() && tools_button(ui) {
                        tools.open();
                        *dialog = Some(Dialog::Tools);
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

fn tools_button(ui: &mut Ui) -> bool {
    let button = ui.button("Tools");
    button.on_hover_text("Find a tool by its name.").clicked()
}

fn notice(ui: &mut Ui, desk: &Desk) {
    let Some(notice) = &desk.notice else {
        return;
    };
    // Less would not hold a word.
    if ui.available_width() < 40.0 {
        pass_by(ui, notice);
    } else {
        let text = RichText::new(notice).small().color(palette(ui).header_weak);
        ui.add(Label::new(text).truncate());
    }
}

/// Say it over the window for a moment. Clicks go through it.
fn pass_by(ui: &Ui, notice: &str) {
    /// Seconds.
    const LONG: f64 = 4.0;
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let id = Id::unique("notice that passes by");
    let last: Option<(String, f64)> = ctx.data(|data| data.get_temp(id));
    let since = match last {
        Some((said, since)) if said == notice => since,
        _ => {
            ctx.data_mut(|data| data.insert_temp(id, (notice.to_owned(), now)));
            now
        }
    };
    let left = LONG - (now - since);
    if left <= 0.0 {
        return;
    }
    ctx.request_repaint_after(Duration::from_secs_f64(left));
    let style = ctx.style_of(ctx.theme());
    Area::new(id)
        .order(Order::Tooltip)
        .interactable(false)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -36.0))
        .show(ctx, |ui| {
            Frame::popup(&style).show(ui, |ui| ui.label(notice));
        });
}

fn menu(ui: &mut Ui, desk: &mut Desk, dialog: &mut Option<Dialog>, tools: &mut Toolbox) {
    // Reset what `on_header` changed, inside the menu.
    let style = ui.ctx().style_of(ui.ctx().theme());
    let button = Button::new("").min_size(ui.spacing().interact_size);
    let (response, _) = MenuButton::from_button(button).ui(ui, |ui| {
        ui.set_style(style);
        let has_keyboard = ui.visuals().widgets.active.bg_stroke;
        menu_style(ui.style_mut());
        ui.visuals_mut().widgets.active.bg_stroke = has_keyboard;
        ui.spacing_mut().button_padding = vec2(10.0, 4.0);
        if is_short(ui) {
            tighten(ui);
        }
        ui.set_min_width(210.0);
        files(ui, desk);
        graph(ui, desk, tools);
        if let Some(report) = desk.report() {
            let about = Button::new(format!("What came from {}…", report.file)).truncate();
            if ui.add(about).clicked() {
                *dialog = Some(Dialog::Brought { details: false });
            }
        }
        ui.separator();
        look(ui);
        length_line(ui, desk);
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
    if ui.button("Open a video, pictures or project…").clicked() {
        desk.request(Request::AskWhatToOpen);
    }
    // Side by side, as the menu fills the height of a small window.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let folder = ui.button("Open a folder…");
        if folder.on_hover_text("Of numbered pictures").clicked() {
            desk.request(Request::AskForFolder);
            ui.close();
        }
        if ui.button("Open the sample clip").clicked() {
            desk.open_sample();
            ui.close();
        }
    });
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
    let graphed = desk
        .session_mut()
        .is_some_and(|s| s.has_points() && s.project().has_times().is_ok());
    let table = Button::new("Save table for a spreadsheet…");
    if ui.add_enabled(graphed, table).clicked() {
        desk.request(Request::AskWhereToPutTable(&FORMATS[0]));
    }
    // The others share one line, so that the menu fits however many there are.
    ui.add_enabled_ui(graphed, |ui| {
        ui.menu_button("Save table as", |ui| {
            for format in &FORMATS[1..] {
                if ui.button(format!("{}…", format.name)).clicked() {
                    desk.request(Request::AskWhereToPutTable(format));
                }
            }
        });
    });
}

fn graph(ui: &mut Ui, desk: &mut Desk, tools: &mut Toolbox) {
    let can_save = desk
        .session_mut()
        .is_some_and(|session| save_graph::is_possible(session));
    let there_is = desk
        .session_mut()
        .map(|session| save_graph::there_is(session));
    let shown = ui.add_enabled_ui(can_save, |ui| {
        let choices = |ui: &mut Ui| save_graph::choices(ui, there_is.unwrap_or_default());
        ui.menu_button(save_graph::NAME, choices).inner
    });
    if let Some(Some(wish)) = shown.inner {
        save_graph::grant(wish, ui.ctx(), desk, tools);
    }
}

/// The line has done its work once there is a graph, and may be in the way.
fn length_line(ui: &mut Ui, desk: &mut Desk) {
    let Some(session) = desk.session_mut().filter(|session| session.has_line()) else {
        return;
    };
    let mut shown = !session.is_line_hidden();
    let tick = Checkbox::new(&mut shown, "Show the length line");
    if ui.add_enabled(session.is_settled(), tick).changed()
        && let Err(why) = session.hide_line(!shown)
    {
        desk.problem = Some(why);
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
