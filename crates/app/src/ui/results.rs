//! Under the graph: the best-fit curve, its numbers, and what to be wary of.

use super::theme::palette;
use crate::model::{Kind, Session, curve_hint, curve_name, equation, main_parameter, parameters};
use eframe::egui::{
    Button, Color32, RichText, ScrollArea, Slider, Ui, Vec2, containers::menu::MenuButton, vec2,
};
use tracker_core::fit::{Fit, Model};
use tracker_core::kinematics::{MAX_WINDOW, MIN_WINDOW};
use tracker_core::project::Axis;

/// Curves with a button of their own. The others are in a menu.
const COMMON: [Model; 2] = [Model::Line, Model::Parabola];

/// At most this much of the room goes to the numbers. In a short window they
/// scroll, and the graph keeps the rest.
fn share(room: f32) -> f32 {
    if room < 220.0 {
        30.0
    } else {
        0.45 * room - 34.0
    }
}

pub fn show(ui: &mut Ui, session: &mut Session, room: f32) {
    curves(ui, session);
    let height = share(room);
    // A deeper one would dim the only line that shows in a short window.
    ui.spacing_mut().scroll.fade.size = 6.0;
    ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            match session.fit() {
                Some((axis, Ok(fit))) => numbers(ui, session, fit, axis),
                Some((_, Err(why))) => {
                    ui.label(why);
                }
                None => {}
            }
            if session.kind() != Kind::Position {
                smoothing(ui, session);
            }
            for note in &session.analysis().notes {
                ui.label(RichText::new(format!("Note: {note}")).small().weak());
            }
        });
}

fn curves(ui: &mut Ui, session: &mut Session) {
    let chosen = session.project().fit.map(|f| f.model);
    let can = session.way().axis().is_some() && session.is_settled();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label("Best fit");
        for model in COMMON {
            if curve(ui, can, model, chosen == Some(model)) {
                session.set_curve((chosen != Some(model)).then_some(model));
            }
        }
        let other = chosen.filter(|m| !COMMON.contains(m));
        let face = other.map_or("More", curve_name);
        let button = Button::selectable(other.is_some(), face).frame_when_inactive(true);
        ui.add_enabled_ui(can, |ui| {
            MenuButton::from_button(button).ui(ui, |ui| {
                for model in Model::ALL {
                    if !COMMON.contains(&model) && curve(ui, true, model, chosen == Some(model)) {
                        session.set_curve(Some(model));
                    }
                }
                if ui.button("No curve").clicked() {
                    session.set_curve(None);
                }
            });
        });
    });
}

fn curve(ui: &mut Ui, can: bool, model: Model, chosen: bool) -> bool {
    let button = Button::selectable(chosen, curve_name(model)).frame_when_inactive(true);
    ui.add_enabled(can, button)
        .on_hover_text(curve_hint(model))
        .on_disabled_hover_text("Curves are fitted to x or y, once tracking is done.")
        .clicked()
}

fn numbers(ui: &mut Ui, session: &Session, fit: &Fit, axis: Axis) {
    let colour = palette(ui).fit;
    let scale = session.project().calibration.scale_uncertainty();
    let told = parameters(fit, axis, &session.analysis().unit, scale);
    let main = main_parameter(fit.model);
    ui.spacing_mut().item_spacing = vec2(18.0, 3.0);
    if let Some((words, symbol, value)) = told.get(main) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            swatch(ui, colour);
            ui.label(RichText::new(format!("{words} {symbol} = {value}")).size(17.0));
        });
    }
    ui.horizontal_wrapped(|ui| {
        for (i, (words, symbol, value)) in told.iter().enumerate() {
            if i != main {
                ui.label(RichText::new(format!("{words} {symbol} = {value}")).size(13.0));
            }
        }
    });
    let small = |text: String| RichText::new(text).small().weak();
    ui.label(small(equation(fit.model, axis)));
    let counts = if scale > 0.0 {
        "± is the 95 % interval, from the tracking and from marking the length."
    } else {
        "± is the 95 % interval, from the tracking."
    };
    ui.label(small(counts.into()));
}

/// Shows which line on the graph the numbers belong to.
fn swatch(ui: &mut Ui, colour: Color32) {
    let sense = eframe::egui::Sense::hover();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), sense);
    let line = rect.shrink2(vec2(0.0, 6.5));
    ui.painter().rect_filled(line, 1.5, colour);
}

fn smoothing(ui: &mut Ui, session: &mut Session) {
    let mut window = session.project().window;
    ui.horizontal(|ui| {
        let slider = Slider::new(&mut window, MIN_WINDOW..=MAX_WINDOW)
            .step_by(2.0)
            .text("points smoothed together");
        let slider = ui
            .add_enabled(session.is_settled(), slider)
            .on_hover_text("More points give a steadier graph, but flatten quick changes.");
        if slider.changed() {
            session.set_window(window);
        }
        if slider.drag_stopped() || slider.lost_focus() {
            session.settle();
        }
    });
}
