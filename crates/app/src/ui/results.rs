//! Under the graph: the best-fit curve, its numbers, and what to be wary of.

use super::screen::Screen;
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

/// With this much height the explanations show without being asked for.
const ROOMY: f32 = 480.0;

/// With this much width the main number has its name beside it.
const NAMED: f32 = 440.0;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen, room: f32) {
    curves(ui, session);
    let warnings = session.warnings();
    let open = screen.detail.unwrap_or(room > ROOMY);
    ui.horizontal_wrapped(|ui| {
        main_number(ui, session);
        if has_detail(session, &warnings) {
            let button = Button::selectable(open, RichText::new("More detail").small());
            if ui.add(button.frame_when_inactive(true)).clicked() {
                screen.detail = Some(!open);
            }
        }
    });
    if let Some(warning) = in_short(&warnings, open) {
        let ink = palette(ui).on_alert;
        ui.label(RichText::new(warning).small().color(ink));
    }
    if open {
        detail(ui, session, &warnings, room);
    }
}

/// The most serious warning, which stays in sight, and how many more there are.
fn in_short(warnings: &[String], open: bool) -> Option<String> {
    let first = warnings.first()?;
    Some(match warnings.len() - 1 {
        more if more > 0 && !open => format!("{first} (and {more} more)"),
        _ => first.clone(),
    })
}

fn has_detail(session: &Session, warnings: &[String]) -> bool {
    let has_curve = matches!(session.fit(), Some((_, Ok(_))));
    has_curve || session.kind() != Kind::Position || warnings.len() > 1
}

/// What explains the numbers. It scrolls if there is little room, so that the graph
/// keeps the rest.
fn detail(ui: &mut Ui, session: &mut Session, warnings: &[String], room: f32) {
    let height = (0.45 * room - 34.0).max(30.0);
    // A deeper one would dim the only line that shows in a short window.
    ui.spacing_mut().scroll.fade.size = 6.0;
    ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for warning in warnings.iter().skip(1) {
                let ink = palette(ui).on_alert;
                ui.label(RichText::new(warning).small().color(ink));
            }
            if let Some((axis, Ok(fit))) = session.fit() {
                other_numbers(ui, session, fit, axis);
            }
            if session.kind() != Kind::Position {
                smoothing(ui, session);
            }
        });
}

fn curves(ui: &mut Ui, session: &mut Session) {
    let chosen = session.object().fit.map(|f| f.model);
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

/// The number that the curve is mostly fitted for.
fn main_number(ui: &mut Ui, session: &Session) {
    let Some((axis, Ok(fit))) = session.fit() else {
        return;
    };
    let told = parameters(fit, axis, &session.analysis().unit);
    let Some((words, symbol, value)) = told.get(main_parameter(fit.model)) else {
        return;
    };
    let words = if ui.available_width() > NAMED {
        format!("{words} {symbol} = {value}")
    } else {
        format!("{symbol} = {value}")
    };
    swatch(ui, palette(ui).fit);
    let number = ui.label(RichText::new(words).size(17.0));
    number.on_hover_text(what_counts(session));
}

fn other_numbers(ui: &mut Ui, session: &Session, fit: &Fit, axis: Axis) {
    let told = parameters(fit, axis, &session.analysis().unit);
    let main = main_parameter(fit.model);
    ui.spacing_mut().item_spacing = vec2(18.0, 3.0);
    ui.horizontal_wrapped(|ui| {
        for (i, (words, symbol, value)) in told.iter().enumerate() {
            if i != main {
                ui.label(RichText::new(format!("{words} {symbol} = {value}")).size(13.0));
            }
        }
    });
    let small = |text: String| RichText::new(text).small().weak();
    ui.label(small(equation(fit.model, axis)));
    ui.label(small(what_counts(session).into()));
}

fn what_counts(session: &Session) -> &'static str {
    if session.project().calibration.scale_uncertainty() > 0.0 {
        "± is the 95 % interval, from the points and from the length you marked."
    } else {
        "± is the 95 % interval, from the points."
    }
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

#[cfg(test)]
mod tests {
    use super::in_short;

    #[test]
    fn the_most_serious_warning_stays_in_sight() {
        let all = ["No scale.", "Lost.", "Loose."].map(String::from);
        let short = |n: usize, open| in_short(&all[..n], open);
        assert_eq!(short(0, false), None);
        assert_eq!(short(1, false).unwrap(), "No scale.");
        assert_eq!(short(3, false).unwrap(), "No scale. (and 2 more)");
        // The others are all there below it.
        assert_eq!(short(3, true).unwrap(), "No scale.");
    }
}
