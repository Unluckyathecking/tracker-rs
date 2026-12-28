//! What stands beside the video: the numbers, the graph of them, and the curve.

use super::model::{
    Chosen, Half, KEY, Over, Saved, Shown, Side, Sign, View, has_numbers, in_rows, names, on_graph,
    tidy,
};
use super::work::{Answered, about, equation, in_own_units, numbers};
use super::{LINE, NAME, OwnData, STEP};
use crate::model::{Session, Step, curve_name};
use crate::ui::theme::{is_short, palette};
use crate::ui::{Placed, Scatter, is_meant, say, seen, unbroken};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    ComboBox, Key, Label, Modifiers, Response, RichText, Role, ScrollArea, TextEdit, Ui, WidgetInfo,
};
use egui_plot::{Line, Points};
use tracker_core::fit::Model;
use tracker_core::notation;
use tracker_core::sheet::{Sheet, typed_number};
use tracker_core::table::Decimal;

/// The least height of the graph that still shows anything.
const LEAST: f32 = 100.0;

/// More than an equation may have, so that a long one is refused and not cut.
const MOST_TYPED: usize = 400;

const EXAMPLE: &str = "Length (m)   Period (s)\n0.20   0.90\n0.45   1.35\n0.80   1.79";

/// Curves that are not among the ready ones and that experiments at school call for.
const EXAMPLES: [&str; 4] = ["a*x", "a*sqrt(x)", "a*x^n", "a/x + c"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The box with the numbers.
    Numbers,
    /// The button that opens it.
    Button,
}

/// Text in a box that is not in the project, or not yet.
pub struct Draft {
    text: String,
    /// What the project was then. Anything else that has changed it since comes first.
    revision: u64,
}

impl Draft {
    pub fn of(session: &Session, text: String) -> Option<Self> {
        let revision = session.revision();
        Some(Self { text, revision })
    }

    /// After a change that has nothing to do with it.
    pub fn moved(self, session: &Session) -> Option<Self> {
        Self::of(session, self.text)
    }

    pub fn is_current(&self, session: &Session) -> bool {
        self.revision == session.revision()
    }
}

/// What stands in a box: what was typed, or else what the project has.
fn standing(draft: &mut Option<Draft>, session: &Session, saved: &str) -> String {
    *draft = draft.take().filter(|d| d.is_current(session));
    draft.as_ref().map_or(saved, |draft| &draft.text).to_owned()
}

/// A menu with each of these, and which one was chosen. `chosen` is the text on it.
fn menu(
    ui: &mut Ui,
    name: &str,
    chosen: &str,
    width: f32,
    all: &[(String, bool)],
) -> Option<usize> {
    let mut found = None;
    let height = 0.75 * ui.ctx().content_rect().height();
    let combo = ComboBox::from_id_salt((KEY, name)).selected_text(chosen);
    let combo = combo.truncate().width(width).height(height);
    let combo = combo.show_ui(ui, |ui| {
        for (k, (text, is_chosen)) in all.iter().enumerate() {
            if ui.selectable_label(*is_chosen, text).clicked() {
                found = Some(k);
                // A key alone would leave it open.
                ui.close();
            }
        }
    });
    seen(combo.response.accessible_name(name));
    found
}

impl OwnData {
    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) {
        // From the top of the panel, wherever it has been scrolled to.
        let (top, room) = (ui.cursor().top(), ui.clip_rect().height());
        let Some(shown) = self.shown(session) else {
            return;
        };
        self.begin(ui, session, &shown);
        self.is_typing = false;
        if self.is_open {
            self.write(ui, session, &shown);
        }
        // One place however much is in it, or what comes after would lose the keyboard.
        ui.vertical(|ui| {
            if let Some(why) = &self.problem {
                say(ui, why, true);
            }
            if let Some(Err(why)) = &shown.sheet {
                say(ui, why, true);
            }
        });
        let Some(Ok(sheet)) = &shown.sheet else {
            return;
        };
        self.columns(ui, session, &shown, sheet);
        let view = match &shown.view {
            Some(Ok(view)) if !view.points.is_empty() => view,
            Some(Ok(view)) => {
                say(ui, "No row has a number for both axes.", true);
                notes(ui, view);
                return;
            }
            Some(Err(why)) => {
                say(ui, why, true);
                // How it was read may be the reason.
                for note in &sheet.notes {
                    say(ui, &note.to_string(), true);
                }
                return;
            }
            None => return,
        };
        let answered = match self.kept(session).question {
            Some(Ok(question)) => Some(Ok(self.ask(session, &question))),
            Some(Err(why)) => Some(Err(why)),
            None => None,
        };
        let done = match &answered {
            Some(Ok(answered)) => answered.as_deref(),
            _ => None,
        };
        let below = match (is_short(ui), &shown.saved.curve) {
            (true, None) => 34.0,
            (true, Some(_)) => 64.0,
            (false, None) => 110.0,
            (false, Some(_)) => 230.0,
        };
        let above = ui.cursor().top() - top;
        let height = (room - above - below).max(LEAST);
        graph(ui, view, done, height);
        if !view.left_out.is_empty() {
            let told = format!(
                "Not on the graph: {}. See below.",
                in_rows(&view.left_out).to_lowercase()
            );
            say(ui, &told, true);
        }
        self.curve(ui, session, &shown);
        ui.vertical(|ui| match &answered {
            Some(Err(why)) => {
                say(ui, why, true);
            }
            Some(Ok(None)) => {
                ui.label("Fitting the curve…");
            }
            Some(Ok(Some(answered))) => result(ui, &shown, view, answered),
            None => {}
        });
        notes(ui, view);
        self.over(ui, session, &shown, view);
    }

    /// The buttons that numbers come in with.
    fn begin(&mut self, ui: &mut Ui, session: &mut Session, shown: &Shown) {
        ui.horizontal_wrapped(|ui| {
            let name = if self.is_open {
                "Close numbers"
            } else {
                "Edit numbers"
            };
            let button = seen(ui.button(name));
            if self.focus == Some(Focus::Button) {
                self.focus = None;
                button.request_focus();
            }
            if button.clicked() {
                self.is_open = !self.is_open;
                self.focus = self.is_open.then_some(Focus::Numbers);
            }
            let file = seen(ui.button("Open a .csv file…"));
            if file.clicked() {
                self.problem = None;
                session.ask_for_table(KEY);
            }
            let has_any = !shown.text.is_empty();
            if has_any && !is_short(ui) && is_meant(&seen(ui.button("Remove data"))) {
                self.change(session, |saved| *saved = Saved::default());
                self.is_open = true;
                self.focus = Some(Focus::Numbers);
            }
        });
    }

    /// The box for the numbers.
    fn write(&mut self, ui: &mut Ui, session: &mut Session, shown: &Shown) {
        let mut text = standing(&mut self.numbers, session, &shown.text);
        let rows = if is_short(ui) { 4 } else { 8 };
        let height = rows as f32 * 18.0;
        let area = ScrollArea::vertical().id_salt("numbers").max_height(height);
        let area = area.min_scrolled_height(height);
        let field = area.show(ui, |ui| {
            let field = TextEdit::multiline(&mut text)
                .id_salt("numbers of your own data")
                .hint_text(EXAMPLE)
                .desired_rows(rows)
                .desired_width(f32::INFINITY);
            ui.add(field).accessible_name("Your numbers")
        });
        let field = field.inner;
        if self.focus == Some(Focus::Numbers) {
            self.focus = None;
            field.request_focus();
            // More rows go below the others.
            let end = CCursorRange::one(CCursor::new(text.chars().count()));
            let mut state = TextEditState::load(ui.ctx(), field.id).unwrap_or_default();
            state.cursor.set_char_range(Some(end));
            state.store(ui.ctx(), field.id);
        }
        self.is_typing = field.has_focus();
        if field.changed() {
            let text = tidy(&text);
            let mut saved = shown.saved.clone();
            saved.set_text(&text);
            // All that is typed until the box is left is one step to undo.
            self.problem = session.adjust_part(KEY, STEP, &saved).err();
            self.numbers = self
                .problem
                .is_some()
                .then(|| Draft::of(session, text))
                .flatten();
        }
        if field.lost_focus() {
            session.settle();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Decimal sign");
            let found = match &shown.sheet {
                Some(Ok(sheet)) if sheet.decimal == Decimal::Comma => "Found: comma",
                Some(Ok(_)) => "Found: point",
                _ => "Find it",
            };
            let all = [
                (found, None),
                ("Point (1.5)", Some(Sign::Point)),
                ("Comma (1,5)", Some(Sign::Comma)),
            ];
            let now = all.iter().find(|(_, sign)| *sign == shown.saved.sign);
            let now = now.map_or(found, |(text, _)| text);
            let each = all.map(|(text, sign)| (text.to_owned(), sign == shown.saved.sign));
            if let Some(k) = menu(ui, "Decimal sign of your numbers", now, 100.0, &each) {
                self.change(session, |saved| saved.sign = all[k].1);
            }
        });
    }

    /// Which column goes where, on as few lines as there is room for.
    fn columns(&mut self, ui: &mut Ui, session: &mut Session, shown: &Shown, sheet: &Sheet) {
        let names = names(sheet);
        let view = shown.view.as_ref().and_then(|view| view.as_ref().ok());
        let usable = |k: &usize| has_numbers(&sheet.columns[*k]);
        let usable: Vec<usize> = (0..names.len()).filter(usable).collect();
        let width = (0.5 * (ui.max_rect().width() - 100.0)).clamp(48.0, 200.0);
        for (side, name, half_name, before) in [
            (Side::Up, "Column for the side", "± of the side", "Up"),
            (
                Side::Across,
                "Column for the bottom",
                "± of the bottom",
                "Along",
            ),
        ] {
            let place = view.map(|view| view.columns[side as usize]);
            let half = view.and_then(|view| view.halves[side as usize]);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_sized([36.0, 16.0], Label::new(RichText::new(before).small()));
                let now = place.map_or("Choose a column", |k| &names[k]);
                let all = usable
                    .iter()
                    .map(|k| (names[*k].clone(), Some(*k) == place));
                if let Some(k) = menu(ui, name, now, width, &all.collect::<Vec<_>>()) {
                    self.change(session, |saved| saved.choose(side, usable[k]));
                }
                ui.label("±");
                // The whole word would be cut off in the smallest window.
                let none = if ui.available_width() < 80.0 {
                    "No"
                } else {
                    "None"
                };
                let now = half.map_or(none, |k| &names[k]);
                let all = usable.iter().map(|k| (names[*k].clone(), Some(*k) == half));
                let none = ("None".to_owned(), half.is_none());
                let all: Vec<_> = [none].into_iter().chain(all).collect();
                let room = (ui.available_width() - 4.0).clamp(48.0, width);
                if let Some(k) = menu(ui, half_name, now, room, &all) {
                    let chosen = k.checked_sub(1).map_or(Half::None, |k| Half::In(usable[k]));
                    self.change(session, |saved| *saved.half(side) = chosen);
                }
            });
        }
    }

    /// Which curve to fit, and the box for an equation.
    fn curve(&mut self, ui: &mut Ui, session: &mut Session, shown: &Shown) {
        let chosen = &shown.saved.curve;
        ui.horizontal_wrapped(|ui| {
            ui.label("Curve");
            let ready = Model::ALL.map(|model| (curve_name(model), Some(Chosen::Ready(model))));
            let typed = match chosen {
                Some(typed @ Chosen::Typed(_)) => typed.clone(),
                _ => Chosen::Typed(String::new()),
            };
            let all = [("None", None)].into_iter().chain(ready);
            let all: Vec<_> = all.chain([("Your equation", Some(typed))]).collect();
            let now = all.iter().find(|(_, curve)| curve == chosen);
            let now = now.map_or("None", |(name, _)| name);
            let each = all
                .iter()
                .map(|(name, curve)| ((*name).to_owned(), curve == chosen));
            let each: Vec<_> = each.collect();
            if let Some(k) = menu(ui, "Curve through your data", now, 130.0, &each) {
                self.change(session, |saved| saved.curve = all[k].1.clone());
            }
        });
        let Some(Chosen::Typed(saved)) = chosen else {
            return;
        };
        let mut text = standing(&mut self.equation, session, saved);
        let field = ui.horizontal(|ui| {
            ui.label("y =");
            let field = TextEdit::singleline(&mut text)
                .id_salt("equation for your own data")
                .hint_text("such as a*x^2 + c")
                .char_limit(MOST_TYPED)
                .desired_width(f32::INFINITY);
            seen(ui.add(field).accessible_name("Equation for your data"))
        });
        let field = field.inner;
        if field.changed() {
            self.equation = Draft::of(session, text);
        }
        if left(ui, &field) {
            self.take_equation(session);
        }
        if let Some(about) = in_own_units(notation::in_equations) {
            say(ui, &about, false);
        }
        if saved.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for example in EXAMPLES {
                    if seen(ui.button(example)).clicked() {
                        self.equation = Draft::of(session, example.into());
                        self.take_equation(session);
                    }
                }
            });
        }
    }

    pub(super) fn take_equation(&mut self, session: &mut Session) {
        if let Some(draft) = self.equation.take()
            && draft.revision == session.revision()
        {
            let text = draft.text.trim().to_owned();
            self.change(session, |saved| saved.curve = Some(Chosen::Typed(text)));
        }
    }

    /// Whether the numbers are shown over the motion too, and how much later.
    fn over(&mut self, ui: &mut Ui, session: &mut Session, shown: &Shown, view: &View) {
        if session.step() != Step::Graph {
            return;
        }
        if let Some(why) = view.why_not_over(session) {
            say(ui, &why, false);
            return;
        }
        let (quantity, _) = on_graph(session);
        let over = shown.saved.over.as_ref();
        let over = over.filter(|over| over.quantity == quantity.name());
        let mut is_over = over.is_some();
        let name = format!("Show over the graph of {}", quantity.name().to_lowercase());
        if seen(ui.checkbox(&mut is_over, name)).changed() {
            let shift = shown.saved.over.as_ref().map_or(0.0, |over| over.shift);
            let over = is_over.then(|| Over {
                quantity: quantity.name().into(),
                shift,
            });
            self.change(session, |saved| saved.over = over);
        }
        let Some(over) = over else {
            return;
        };
        let mut text = standing(&mut self.shift, session, &over.shift.to_string());
        let field = ui.horizontal(|ui| {
            ui.label("Time shift");
            let field = TextEdit::singleline(&mut text)
                .id_salt("time shift of your own data")
                .char_limit(30)
                .desired_width(64.0);
            let field = seen(ui.add(field).accessible_name("Time shift of your data"));
            ui.label("s");
            field
        });
        let field = field.inner;
        if field.changed() {
            self.shift = Draft::of(session, text);
        }
        if left(ui, &field) {
            self.take_shift(session);
        }
        let told = format!(
            "The shift is added to your times. “{LINE}” is a dashed line there. Close {NAME} to \
             see it."
        );
        say(ui, &told, false);
    }

    pub(super) fn take_shift(&mut self, session: &mut Session) {
        /// Longer than any clip, and seconds since 1970 too.
        const MOST: f64 = 1e10;
        let Some(draft) = self.shift.take() else {
            return;
        };
        if draft.revision != session.revision() {
            return;
        }
        match typed_number(&draft.text).filter(|shift| shift.abs() <= MOST) {
            Some(shift) => self.change(session, |saved| {
                if let Some(over) = &mut saved.over {
                    over.shift = shift;
                }
            }),
            None => {
                self.problem =
                    Some("The time shift has to be a number of seconds, such as 0.35.".into());
            }
        }
    }
}

/// Whether somebody has finished typing in a box. Enter would also mean something to the rest
/// of the window.
fn left(ui: &Ui, field: &Response) -> bool {
    if field.lost_focus() {
        ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        ui.ctx().request_repaint();
    }
    field.lost_focus()
}

fn graph(ui: &mut Ui, view: &View, answered: Option<&Answered>, height: f32) {
    let p = palette(ui);
    let graph = Scatter {
        id: "own data",
        across: &view.across,
        up: &view.up,
        points: &view.points,
        height,
    };
    let found = answered.and_then(|answered| answered.found.as_ref().ok());
    let [low, high] = graph.ends(1);
    let room = high - low;
    let shown = graph.show(ui, p.ink.gamma_multiply(0.8), |plot| {
        if let Some(found) = found {
            // Where it runs far away from all points it would press them flat.
            let place = found.line.iter().map(|[x, y]| {
                let [x, y] = [view.across.at(*x), view.up.at(*y)];
                let is_near = (low - 0.5 * room..=high + 0.5 * room).contains(&y);
                [x, if is_near || room == 0.0 { y } else { f64::NAN }]
            });
            let line = Line::new("curve", place.collect::<Vec<_>>());
            plot.line(line.color(p.fit).width(2.0).allow_hover(false));
        }
        let dots: Vec<[f64; 2]> = view.points.iter().map(|point: &Placed| point.at).collect();
        let dots = Points::new("points", dots).radius(3.0).color(p.ink);
        plot.points(dots.allow_hover(false));
    });
    let name = format!(
        "Your data: {} against {}, {} points",
        view.up.label(),
        view.across.label(),
        view.points.len()
    );
    let info = || WidgetInfo::labeled(Role::Canvas, true, &name);
    seen(shown.response).widget_info(info);
}

fn result(ui: &mut Ui, shown: &Shown, view: &View, answered: &Answered) {
    let Some(curve) = &shown.saved.curve else {
        return;
    };
    let found = match &answered.found {
        Ok(found) => found,
        Err(why) => {
            say(ui, why, true);
            return;
        }
    };
    let (numbers, without) = in_own_units(|| numbers(curve, &found.fit, view));
    for number in numbers {
        // A number must not be read without its uncertainty.
        let text = RichText::new(unbroken(&number))
            .size(15.0)
            .color(palette(ui).ink);
        ui.add(Label::new(text).wrap());
    }
    for doubt in &found.fit.doubts {
        say(ui, &doubt.to_string(), true);
    }
    let names = [&view.up, &view.across].map(|axis| axis.label());
    let equation = equation(curve);
    say(
        ui,
        &format!("{equation}, where y is {} and x is {}.", names[0], names[1]),
        false,
    );
    say(ui, &in_own_units(|| about(&found.fit, view)), false);
    if !without.is_empty() {
        let told = format!("No unit can be worked out for {}.", without.join(" and "));
        say(ui, &told, false);
    }
}

fn notes(ui: &mut Ui, view: &View) {
    for (note, is_warning) in &view.notes {
        say(ui, note, *is_warning);
    }
}
