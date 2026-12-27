//! Under the graph: the best-fit curve, its numbers, and what to be wary of.

use super::is_marking;
use super::objects;
use super::remarks::{Headline, say};
use super::screen::Screen;
use super::theme::{is_short, is_small, palette};
use super::to_check;
use super::widgets::{fits, whole_number};
use crate::model::{
    Kind, Remark, Session, curve_hint, curve_name, equation, main_parameter, parameters,
};
use eframe::egui::{
    Button, Color32, FontId, Id, RichText, ScrollArea, Slider, TextStyle, Ui, UiBuilder, Vec2,
    containers::menu::MenuButton, vec2,
};
use tracker_core::fit::{Fit, Model};
use tracker_core::kinematics::{MAX_WINDOW, MIN_WINDOW};
use tracker_core::project::Axis;

/// Curves with a button of their own. The others are in a menu.
const COMMON: [Model; 2] = [Model::Line, Model::Parabola];

/// With this much height the explanations show without being asked for.
const ROOMY: f32 = 480.0;

/// What the graph and its axis need of a window that is not short, for its points to be
/// told apart. Explanations that nobody asked for may not take it.
pub const GRAPH: f32 = 310.0;

/// With this much width the main number has its name beside it.
const NAMED: f32 = 440.0;

/// With this much width the buttons for the curves have a label before them.
const LABELLED: f32 = 290.0;

/// As long as what [`Session::left_out`] mostly says.
const LEFT_OUT: &str = "The uncertainty does not cover a scale nearer to the camera or further \
                        away than the object, or a lens that bends the picture.";

const MORE_DETAIL: &str = "More detail";

/// There is `room` for the graph and this. The `names` of several objects have taken some
/// already, which comes from the details too, so that they cost the graph nothing.
pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen, room: f32, names: f32) {
    let room = room + names;
    let top = ui.cursor().top();
    curves(ui, session);
    // The graph has its place before the first point is marked, with nothing to remark on.
    let is_early = is_marking(session) && session.analysis().rows.is_empty();
    let remarks = match is_early {
        true => Vec::new(),
        false => session.remarks(),
    };
    let open = screen.detail.unwrap_or(room > ROOMY);
    // The names of several objects leave no room for all of it. The button gives the rest.
    let in_brief = session.has_several() && screen.detail.is_none();
    let shows_all = open && !in_brief;
    // Unless the strip above the video has room for it.
    let here = match &screen.headline {
        Some(_) => None,
        None if is_small(ui) && !is_marking(session) => None,
        None => Headline::new(ui, &remarks, open),
    };
    let headline = screen.headline.as_ref().or(here.as_ref());
    let cut = headline.is_some_and(|headline| headline.is_cut);
    let mut has_button =
        has_detail(session, &remarks, cut) || (is_small(ui) && session.left_out().is_some());
    let is_told = |remark: &Remark| headline.is_some_and(|headline| headline.tells(remark));
    let rest = remarks.iter().filter(|remark| cut || !is_told(remark));
    let rest: Vec<&Remark> = rest.collect();
    ui.horizontal_wrapped(|ui| {
        main_number(ui, session);
        // After a long number it would take a row of its own from the graph.
        let can_go_below = is_short(ui) && here.is_some();
        if has_button && (!can_go_below || has_room_for_button(ui)) {
            more_detail(ui, screen, shows_all);
            has_button = false;
        }
    });
    if let Some(headline) = here {
        if has_button {
            ui.horizontal(|ui| {
                // A little more room for the words can save a line, which the graph gets.
                ui.spacing_mut().button_padding.x = 4.0;
                ui.spacing_mut().item_spacing.x = 5.0;
                more_detail(ui, screen, shows_all);
                headline.show(ui);
            });
        } else {
            headline.show(ui);
        }
    }
    if !is_short(ui) {
        left_out(ui, session);
    }
    if open {
        let is_asked_for = screen.detail == Some(true);
        let above = ui.cursor().top() - top + names;
        let height = room_for_detail(ui, room, above, is_asked_for);
        detail(ui, session, &rest, height, in_brief);
    }
}

/// Shows all the explanations, or hides them again.
fn more_detail(ui: &mut Ui, screen: &mut Screen, shows_all: bool) {
    let button = Button::selectable(shows_all, RichText::new(MORE_DETAIL).small());
    if ui.add(button.frame_when_inactive(true)).clicked() {
        screen.detail = Some(!shows_all);
    }
}

fn has_room_for_button(ui: &Ui) -> bool {
    let left = ui.available_size_before_wrap().x - 2.0 * ui.spacing().button_padding.x;
    let font = TextStyle::Small.resolve(ui.style());
    fits(ui, MORE_DETAIL, font, left)
}

/// How high the explanations may be, below other things that are this high. What had to
/// be told there takes its height from them, as the graph cannot scroll.
fn room_for_detail(ui: &Ui, room: f32, above: f32, is_asked_for: bool) -> f32 {
    // Two rows are always there: the curves, and the main number.
    let spacing = ui.spacing();
    let rows = 2.0 * (spacing.interact_size.y + spacing.item_spacing.y);
    let share = 0.45 * room - 34.0 - (above - rows).max(0.0);
    let most = if is_asked_for || is_short(ui) {
        share
    } else {
        share.min(room - above - GRAPH)
    };
    most.max(30.0)
}

/// Under the video of a small window: what to be most wary of, or else what no uncertainty
/// covers, which is among the details as well.
pub fn beside_graph(ui: &mut Ui, session: &Session, screen: &Screen) {
    let remarks = match &screen.headline {
        None if !is_marking(session) => session.remarks(),
        _ => Vec::new(),
    };
    let headline = Headline::new(ui, &remarks, screen.detail == Some(true));
    let to_check = to_check::words_beside_graph(ui, session, screen);
    // While marking, a remark that comes with a new point would move the video from under the
    // next click. It is told under the graph instead.
    if headline.is_none() && to_check.is_none() {
        left_out(ui, session);
    }
    if let Some(headline) = headline {
        headline.show(ui);
    }
    if let Some(words) = to_check {
        say(ui, &words, !session.is_check_advice());
    }
}

/// What no uncertainty here covers. In a short window there is only room for it under
/// the video.
pub fn left_out(ui: &mut Ui, session: &Session) {
    if let Some(told) = session.left_out() {
        say(ui, told, false);
    } else if is_marking(session) {
        // It comes with the first point and may not move the video then.
        ui.scope(|ui| {
            ui.set_invisible();
            say(ui, LEFT_OUT, false);
        });
    }
}

fn has_detail(session: &Session, remarks: &[Remark], cut: bool) -> bool {
    let explains = !session.about_uncertainties().is_empty();
    explains || session.kind() != Kind::Position || remarks.len() > 1 || cut
}

/// What explains the numbers. It scrolls if there is little room, so that the graph
/// keeps the rest.
fn detail(ui: &mut Ui, session: &mut Session, remarks: &[&Remark], height: f32, in_brief: bool) {
    // A deeper one would dim the only line that shows in a short window.
    ui.spacing_mut().scroll.fade.size = 6.0;
    ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for remark in remarks {
                say(ui, &remark.text, remark.is_warning);
            }
            if let Some((axis, Ok(fit))) = session.fit() {
                other_numbers(ui, session, fit, axis);
            }
            let about = match in_brief {
                true => session.about_uncertainties_in_brief(),
                false => session.about_uncertainties(),
            };
            if !about.is_empty() {
                say(ui, &about, false);
            }
            if is_small(ui) {
                left_out(ui, session);
            }
            if let Some(from) = session.measured_from() {
                say(ui, from, false);
            }
            if session.kind() != Kind::Position {
                // Or a click on a curve, which adds numbers above this, would lose what
                // was typed here.
                let same = UiBuilder::new().scope_id(Id::unique("smoothing"));
                ui.scope_builder(same, |ui| smoothing(ui, session));
            }
        });
}

fn curves(ui: &mut Ui, session: &mut Session) {
    let chosen = session.curve_chosen().map(|f| f.model);
    let can = session.way().axis().is_some() && session.is_settled();
    let is_tight = objects::is_tight(ui);
    let is_beside = objects::is_narrow(ui) && !is_tight;
    // Wrapped, as the name of a chosen curve can be long.
    let has_room = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if is_tight {
            // Or the last button would break its word in two.
            ui.spacing_mut().button_padding.x = 5.0;
        }
        if ui.available_width() > LABELLED {
            ui.label("Best fit");
        }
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
        // A row that is wider than its place would push what is under it out of sight.
        let has_room = ui.available_size_before_wrap().x >= ui.spacing().interact_size.x;
        if is_beside && has_room {
            objects::add_to_one(ui, session, false);
        }
        has_room
    });
    if is_beside && !has_room.inner {
        objects::add_to_one(ui, session, false);
    }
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
    let value = unbroken(value);
    let words = if ui.available_width() > NAMED {
        format!("{words} {symbol} = {value}")
    } else {
        format!("{symbol} = {value}")
    };
    swatch(ui, palette(ui).fit);
    let number = ui.label(RichText::new(words).size(17.0));
    number.on_hover_text(session.about_uncertainties());
}

/// A line of text may end before an uncertainty, but not between a number and its unit.
pub fn unbroken(value: &str) -> String {
    let tied = value.replace(' ', "\u{a0}");
    tied.replace("\u{a0}±\u{a0}", " ± ")
        .replace(",\u{a0}", ", ")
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
            let number = format!("{words} {symbol} = {}", unbroken(value));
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
            .custom_parser(whole_number)
            // Or "1" would count on the way to "15".
            .update_while_editing(false)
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
