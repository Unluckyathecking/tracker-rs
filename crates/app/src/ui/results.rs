//! Under the graph: the best-fit curve, its numbers, and what to be wary of.

use super::screen::Screen;
use super::theme::{is_short, palette};
use super::widgets::fits;
use crate::model::{Kind, Session, curve_hint, curve_name, equation, main_parameter, parameters};
use eframe::egui::{
    Button, Color32, FontId, RichText, ScrollArea, Slider, TextStyle, Ui, Vec2,
    containers::menu::MenuButton, vec2,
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
    let more = match warnings.len() {
        n if n > 1 && !open => format!("and {} more", n - 1),
        _ => String::new(),
    };
    let told = warnings.first().map(|first| {
        if is_short(ui) {
            headline(ui, first, &more)
        } else {
            format!("{first} {more}").trim_end().to_owned()
        }
    });
    let whole = |told: &String| {
        warnings
            .first()
            .is_some_and(|first| told.starts_with(first))
    };
    let cut = !told.as_ref().is_none_or(whole);
    ui.horizontal_wrapped(|ui| {
        main_number(ui, session);
        if has_detail(session, &warnings, cut) {
            let button = Button::selectable(open, RichText::new("More detail").small());
            if ui.add(button.frame_when_inactive(true)).clicked() {
                screen.detail = Some(!open);
            }
        }
    });
    if let Some(told) = told {
        warn(ui, &told);
    }
    if open {
        let from = if cut { 0 } else { 1 };
        let rest = warnings.get(from..).unwrap_or_default();
        detail(ui, session, rest, room);
    }
}

/// The most serious warning always stays in sight, and so does how many more there
/// are.
fn warn(ui: &mut Ui, told: &str) {
    let ink = palette(ui).on_alert;
    ui.label(RichText::new(told).small().color(ink));
}

/// As many whole sentences of a warning as fit on one line, but at least the first, so
/// that in a short window the graph keeps the rest.
fn headline(ui: &Ui, warning: &str, more: &str) -> String {
    let ends = warning.match_indices(". ").map(|(at, _)| at + 1);
    let told: Vec<String> = ends
        .chain([warning.len()])
        .map(|end| format!("{} {more}", &warning[..end]).trim_end().to_owned())
        .collect();
    let font = TextStyle::Small.resolve(ui.style());
    let fitting = |told: &&String| fits(ui, told, font.clone(), ui.available_width());
    let longest = told.iter().rev().find(fitting);
    longest.unwrap_or(&told[0]).clone()
}

fn has_detail(session: &Session, warnings: &[String], cut: bool) -> bool {
    let has_curve = matches!(session.fit(), Some((_, Ok(_))));
    has_curve || session.kind() != Kind::Position || warnings.len() > 1 || cut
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
            for warning in warnings {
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
    let chosen = session.curve_chosen().map(|f| f.model);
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
    let font = FontId::proportional(13.0);
    ui.horizontal_wrapped(|ui| {
        let start = ui.cursor().left();
        for (i, (words, symbol, value)) in told.iter().enumerate() {
            if i == main {
                continue;
            }
            let number = format!("{words} {symbol} = {value}");
            // A number must not be read without the rest of it.
            let left = ui.available_size_before_wrap().x;
            if ui.cursor().left() > start && !fits(ui, &number, font.clone(), left) {
                ui.end_row();
            }
            ui.label(RichText::new(number).font(font.clone()));
        }
    });
    let small = |text: String| RichText::new(text).small().weak();
    ui.label(small(equation(fit.model, axis)));
    let drawn = match session.kind() {
        Kind::Position => None,
        Kind::Velocity => Some("The curve is fitted to the positions. This is its slope."),
        Kind::Acceleration => {
            Some("The curve is fitted to the positions. This is how fast its slope changes.")
        }
    };
    if let Some(drawn) = drawn {
        ui.label(small(drawn.into()));
    }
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
    use super::{headline, warn};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const SHORT: &str = "The object was clicked again once.";
    const LONG: &str = "The scale is short in the picture, so every length could be out by 2.1 %.";

    fn shown<'a>(warning: String, width: f32) -> Harness<'a> {
        let all = [warning, "You left out 1 point.".into()];
        let mut window = Harness::builder()
            .with_size([width, 200.0])
            .build_ui(move |ui| {
                let told = headline(ui, &all[0], "and 1 more");
                warn(ui, &told);
            });
        window.run();
        window
    }

    fn height(window: &Harness<'_>, text: &str) -> f32 {
        let rect = window.get_by_label(text).rect();
        assert!(rect.right() <= 320.0, "{rect:?}");
        rect.height()
    }

    #[test]
    fn a_short_window_shows_whole_sentences_and_how_many_others_there_are() {
        let warning = format!("{SHORT} Positions can jump by about a pixel there.");
        let narrow = shown(warning.clone(), 240.0);
        let one_line = height(&shown(SHORT.into(), 320.0), &format!("{SHORT} and 1 more"));
        assert_eq!(height(&narrow, &format!("{SHORT} and 1 more")), one_line);
        let wide = shown(warning.clone(), 800.0);
        wide.get_by_label(&format!("{warning} and 1 more"));
    }

    #[test]
    fn a_sentence_too_long_for_a_line_goes_on_below() {
        let one_line = height(&shown(SHORT.into(), 320.0), &format!("{SHORT} and 1 more"));
        let long = height(&shown(LONG.into(), 240.0), &format!("{LONG} and 1 more"));
        assert!(long > 1.5 * one_line, "{long} and {one_line}");
    }
}
