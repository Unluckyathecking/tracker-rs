//! The tools of the list in the window: finding one, using it and leaving it.

use super::canvas::Canvas;
use super::on_graph::{GraphCanvas, dragged};
use super::plugin::{CallBack, GraphLine, Pasted, Plugin, Touch};
use super::screen::Screen;
use super::theme::{is_short, palette};
use super::view::View;
use crate::model::{Graph, Session};
use eframe::egui::{Button, Key, Label, Pos2, RichText, ScrollArea, TextEdit, Ui, vec2};
use egui_plot::PlotResponse;
use std::cell::Cell;
use tracker_core::export::Part;
use tracker_core::geom::Point;

/// The width of the buttons in the list, which holds the longest name.
const NAME: f32 = 160.0;

pub struct Toolbox {
    make: fn() -> Vec<Box<dyn Plugin>>,
    /// In the order of their names.
    tools: Vec<Box<dyn Plugin>>,
    /// The key of the one that was last told that it is in use.
    told: Option<&'static str>,
    /// The state of the project that the columns are from, and the object they are of.
    columns_of: Option<(u64, u32)>,
    search: String,
    /// The box to search in has just been shown.
    is_new: bool,
}

impl Toolbox {
    pub fn new(make: fn() -> Vec<Box<dyn Plugin>>) -> Self {
        let mut tools = make();
        tools.sort_by_key(|tool| tool.name());
        Self {
            make,
            tools,
            told: None,
            columns_of: None,
            search: String::new(),
            is_new: false,
        }
    }

    /// Start again for another clip.
    pub fn reset(&mut self) {
        *self = Self::new(self.make);
    }

    /// Tell the tools what has changed, and give their columns to the session.
    pub fn catch_up(&mut self, session: &mut Session) {
        for (key, answer) in session.take_answers() {
            if let Some(tool) = self.tools.iter_mut().find(|tool| tool.key() == key) {
                tool.hear(session, answer);
                self.columns_of = None;
            }
        }
        if let Some((key, is_instead)) = session.take_going_on() {
            for tool in self.tools.iter().filter(|tool| tool.key() != key) {
                tool.go_along(session, is_instead);
            }
        }
        let now = session.in_hand();
        if self.told != now {
            let before = std::mem::replace(&mut self.told, now);
            // The one that leaves may still have something to put in order.
            for tool in self.tools.iter_mut().filter(|t| before == Some(t.key())) {
                tool.leave(session);
            }
            for tool in self.tools.iter_mut().filter(|t| now == Some(t.key())) {
                tool.enter(session);
            }
        }
        for tool in &mut self.tools {
            if tool.has_new_columns() {
                self.columns_of = None;
            }
        }
        let now = Some((session.revision(), session.chosen_object().number));
        if self.columns_of != now {
            let columns = self.tools.iter().flat_map(|tool| tool.columns(session));
            let columns = columns.collect();
            session.set_tool_columns(columns);
            let estimates = self.tools.iter().filter_map(|tool| tool.estimates(session));
            let estimates = estimates.collect();
            session.set_estimates(estimates);
            let drawings = self.tools.iter().flat_map(|tool| tool.drawings(session));
            let drawings = drawings.collect();
            session.set_drawings(drawings);
            let effects = self.tools.iter().filter_map(|tool| tool.effect(session));
            let effects = effects.collect();
            session.set_effects(effects);
            let trails = self.tools.iter().flat_map(|tool| tool.trails(session));
            let trails = trails.collect();
            session.set_trails(trails);
            self.columns_of = now;
        }
    }

    fn in_hand(&self, session: &Session) -> Option<&dyn Plugin> {
        let key = session.in_hand()?;
        let tool = self.tools.iter().find(|tool| tool.key() == key)?;
        Some(&**tool)
    }

    /// The name of the tool in use, and what to do with it or why it cannot be used.
    pub fn words(&self, session: &Session) -> Option<(String, String)> {
        let tool = self.in_hand(session)?;
        let hint = tool.why_not(session).unwrap_or_else(|| tool.hint(session));
        Some((tool.name().into(), hint))
    }

    /// The tool that waits for the user to come back to it, and its button.
    pub fn calls_back(&self, session: &Session) -> Option<(&'static str, CallBack)> {
        if session.in_hand().is_some() || !session.is_settled() {
            return None;
        }
        let mut tools = self.tools.iter();
        tools.find_map(|tool| Some((tool.key(), tool.calls_back(session)?)))
    }

    pub fn takes_touches(&self, session: &Session) -> bool {
        let tool = self.in_hand(session);
        tool.is_some_and(|tool| tool.takes_touches() && tool.why_not(session).is_none())
    }

    pub fn touch(&mut self, session: &mut Session, touch: Touch) {
        let key = session.in_hand();
        for tool in self.tools.iter_mut().filter(|t| key == Some(t.key())) {
            tool.touch(session, touch);
        }
    }

    pub fn paste(&mut self, session: &mut Session, text: &str, is_typing: bool) -> Pasted {
        let key = session.in_hand();
        let tool = self.tools.iter_mut().find(|tool| key == Some(tool.key()));
        match tool.filter(|tool| tool.why_not(session).is_none()) {
            Some(tool) => tool.paste(session, text, is_typing),
            None => Pasted::Usual,
        }
    }

    pub fn paint(
        &mut self,
        ui: &Ui,
        view: View,
        session: &mut Session,
        screen: &mut Screen,
        aim: Option<Point>,
    ) {
        let can_use = |tool: &dyn Plugin, session: &Session| {
            session.in_hand() == Some(tool.key()) && tool.why_not(session).is_none()
        };
        let is_held = Cell::new(screen.is_held);
        for tool in &mut self.tools {
            let is_active = can_use(&**tool, session);
            let canvas = Canvas {
                ui,
                view,
                screen,
                frame: screen.shown(),
                aim: aim.filter(|_| is_active),
                is_active,
                is_held: &is_held,
            };
            tool.paint(&canvas, session);
        }
        screen.is_held = is_held.get();
    }

    pub fn has_panel(&self, session: &Session) -> bool {
        let tool = self.in_hand(session);
        tool.is_some_and(|tool| tool.has_panel() && tool.why_not(session).is_none())
    }

    pub fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let key = session.in_hand();
        for tool in self.tools.iter_mut().filter(|t| key == Some(t.key())) {
            ScrollArea::vertical()
                .id_salt(tool.key())
                .auto_shrink(false)
                .show(ui, |ui| tool.panel(ui, session));
        }
    }

    /// Whether the tool in use has the graph.
    pub fn takes_graph(&self, session: &Session) -> bool {
        let tool = self.in_hand(session);
        tool.is_some_and(|tool| tool.takes_graph() && tool.why_not(session).is_none())
    }

    /// Pass on a drag along the graph to the tool that has it, and let it draw there.
    /// `pressed` keeps where the button went down.
    pub fn on_graph(
        &mut self,
        ui: &Ui,
        session: &mut Session,
        graph: &Graph,
        plot: &PlotResponse<()>,
        pressed: &mut Option<Pos2>,
    ) {
        let drag = dragged(ui, pressed, graph, plot);
        let canvas = GraphCanvas {
            ui,
            transform: plot.transform,
            graph,
        };
        let key = session.in_hand();
        for tool in self.tools.iter_mut().filter(|t| key == Some(t.key())) {
            if let Some((from, to)) = drag {
                tool.drag_graph(session, from, to);
            }
            tool.paint_graph(&canvas, session);
        }
    }

    /// What the tools add to the graph, in use or not.
    pub fn graph_lines(&self, session: &Session) -> Vec<GraphLine> {
        let tools = self.tools.iter();
        tools.flat_map(|tool| tool.graph_lines(session)).collect()
    }

    /// What the tool that has the graph says, in the place of the results of the curve. It
    /// takes at most this height.
    pub fn readings(&mut self, ui: &mut Ui, session: &mut Session, height: f32) {
        // A deeper one would dim the last line that shows in a short window.
        ui.spacing_mut().scroll.fade.size = 6.0;
        let key = session.in_hand();
        for tool in self.tools.iter_mut().filter(|t| key == Some(t.key())) {
            ScrollArea::vertical()
                .id_salt((tool.key(), "readings"))
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| tool.readings(ui, session));
        }
    }

    /// What the tool in use has read from the graph, for a picture of it.
    pub fn part_of_picture(&mut self, session: &Session) -> Option<Part> {
        let key = session.in_hand()?;
        let tool = self.tools.iter_mut().find(|tool| tool.key() == key)?;
        tool.part_of_picture(session)
    }

    /// Before the list is shown.
    pub fn open(&mut self) {
        self.search.clear();
        self.is_new = true;
    }

    /// The list of tools and the box to search in. Returns whether one was chosen.
    pub fn choose(&mut self, ui: &mut Ui, session: &mut Session) -> bool {
        let search = |ui: &mut Ui, text: &mut String| {
            let field = TextEdit::singleline(text)
                .hint_text("Type a name, or what you want to do")
                .desired_width(f32::INFINITY);
            ui.add(field).accessible_name("Find a tool")
        };
        // In a short window every line that is saved shows more of the list.
        let is_short = is_short(ui);
        let field = if is_short {
            let line = ui.horizontal(|ui| {
                ui.heading("Tools");
                search(ui, &mut self.search)
            });
            line.inner
        } else {
            ui.heading("Tools");
            search(ui, &mut self.search)
        };
        if std::mem::take(&mut self.is_new) {
            field.request_focus();
        }
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut chosen = None;
        let around = if is_short { 150.0 } else { 230.0 };
        let room = (ui.ctx().content_rect().height() - around).max(80.0);
        // Or it grows for a few frames, and its buttons move.
        let list = ScrollArea::vertical()
            .max_height(room)
            .min_scrolled_height(room);
        list.show(ui, |ui| {
            let found = begun_first(found(&self.tools, &self.search), &self.search);
            let mut none = true;
            for tool in found {
                none = false;
                let why = why_not(tool, session);
                let can_use = why.is_none();
                // Enter takes the first that can be used.
                if row(ui, tool, why) || (entered && can_use && chosen.is_none()) {
                    chosen = Some(tool.key());
                }
            }
            if none {
                ui.label("No tool has that name. Try another word.");
            }
        });
        if let Some(key) = chosen {
            session.pick_up(key);
        }
        chosen.is_some()
    }
}

fn why_not(tool: &dyn Plugin, session: &Session) -> Option<String> {
    if session.is_settled() {
        tool.why_not(session)
    } else {
        Some("Wait until tracking has finished, or stop it first.".into())
    }
}

/// The tools that every word looked for fits, with the one that is meant first, as Enter
/// takes that.
fn found<'a>(tools: &'a [Box<dyn Plugin>], search: &str) -> Vec<&'a dyn Plugin> {
    let search = search.to_lowercase();
    let words = search.split_whitespace();
    let words: Vec<_> = words
        .map(|word| (word, tools.iter().any(|tool| has(tool.search(), word))))
        .collect();
    let ranks = tools.iter().filter_map(|tool| {
        // One that only sets how things look has to be asked for by the beginning of its name,
        // so that "numbers" leads to the numbers.
        let is_named = !tool.is_setting() || tool.name().to_lowercase().starts_with(search.trim());
        let ranks = words
            .iter()
            .map(|(word, is_meant)| rank(&**tool, word, *is_meant, is_named));
        let ranks = ranks.collect::<Option<Vec<_>>>()?;
        Some((ranks.into_iter().max(), &**tool))
    });
    let mut ranks: Vec<_> = ranks.collect();
    // Those of the same rank stay in the order of the list.
    ranks.sort_by_key(|(rank, _)| *rank);
    ranks.into_iter().map(|(_, tool)| tool).collect()
}

/// Whether this is one of the words.
fn has(text: &str, word: &str) -> bool {
    let text = text.to_lowercase();
    text.split_whitespace().any(|own| own == word)
}

/// How far down a tool comes when this word is looked for, if it has it at all. `is_meant`
/// says that some tool is to be found by just this word, and `is_named` that the name of this
/// one counts for more than what else is said about it.
fn rank(tool: &dyn Plugin, word: &str, is_meant: bool, is_named: bool) -> Option<usize> {
    let name = tool.name().to_lowercase();
    if is_named && (name.starts_with(word) || has(&name, word)) {
        // "turn" is Turning, though the protractor is to be found by it.
        Some(0)
    } else if is_named && name.contains(word) {
        // "lab" is not "labels", nor "rows" "Arrows".
        Some(if is_meant { 3 } else { 1 })
    } else {
        let others = format!("{name} {} {}", tool.search(), tool.about()).to_lowercase();
        let begins = others.split_whitespace().any(|own| own.starts_with(word));
        // Nor is "action" "diffraction".
        let rank = if is_meant && !begins { 3 } else { 2 };
        others.contains(word).then_some(rank)
    }
}

/// The same tools, with those whose names begin with what is looked for before the others. So
/// "video" is not the end of another name.
fn begun_first<'a>(mut found: Vec<&'a dyn Plugin>, search: &str) -> Vec<&'a dyn Plugin> {
    let search = search.trim().to_lowercase();
    found.sort_by_key(|tool| !tool.name().to_lowercase().starts_with(&search));
    found
}

/// A button, with what it is for or why it is greyed out beside it.
fn row(ui: &mut Ui, tool: &dyn Plugin, why: Option<String>) -> bool {
    let row = ui.horizontal(|ui| {
        let button = Button::new(tool.name()).min_size(vec2(NAME, 0.0));
        let clicked = ui.add_enabled(why.is_none(), button).clicked();
        let p = palette(ui);
        let (text, ink) = match why {
            Some(why) => (why, p.on_alert),
            None => (tool.about().to_owned(), p.weak),
        };
        ui.vertical(|ui| {
            ui.add(Label::new(RichText::new(text).size(13.0).color(ink)).wrap());
        });
        clicked
    });
    row.inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing;
    use std::cell::RefCell;

    thread_local! {
        static HEARD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Writes down when it is picked up and put away.
    struct Listener(&'static str);

    impl Plugin for Listener {
        fn key(&self) -> &'static str {
            self.0
        }

        fn name(&self) -> &'static str {
            self.0
        }

        fn about(&self) -> &'static str {
            "It listens."
        }

        fn enter(&mut self, _: &mut Session) {
            HEARD.with_borrow_mut(|heard| heard.push(format!("{} enters", self.0)));
        }

        fn leave(&mut self, _: &mut Session) {
            HEARD.with_borrow_mut(|heard| heard.push(format!("{} leaves", self.0)));
        }
    }

    fn two() -> Vec<Box<dyn Plugin>> {
        vec![Box::new(Listener("a")), Box::new(Listener("b"))]
    }

    #[test]
    fn a_tool_leaves_before_the_next_one_enters() {
        let mut tools = Toolbox::new(two);
        let mut session = testing::session();
        for key in ["a", "b", "a"] {
            session.pick_up(key);
            tools.catch_up(&mut session);
        }
        session.put_away();
        tools.catch_up(&mut session);
        let heard = HEARD.take();
        let order = [
            "a enters", "a leaves", "b enters", "b leaves", "a enters", "a leaves",
        ];
        assert_eq!(heard, order);
    }

    #[test]
    fn a_tool_is_found_by_any_of_its_words() {
        let tools = crate::tools::all();
        let found = |search: &str| found(&tools, search).iter().any(|t| t.key() == "tape");
        for search in [
            "",
            "tape",
            "TAPE measure",
            "meas",
            "ruler",
            " distance  tape ",
        ] {
            assert!(found(search), "{search}");
        }
        assert!(!found("tape xyzzy"));
    }

    /// Whoever looks for another tool by one of its words must still get that one.
    #[test]
    fn the_tool_for_other_data_takes_no_word_that_led_elsewhere() {
        const NAME: &str = "Your own data";
        let toolbox = Toolbox::new(crate::tools::all);
        let first = |search: &str| found(&toolbox.tools, search)[0].name();
        let before = |search: &str| {
            let mut found = found(&toolbox.tools, search).into_iter();
            found
                .find(|tool| tool.name() != NAME)
                .map(|tool| tool.name())
        };
        let others = toolbox.tools.iter().filter(|tool| tool.name() != NAME);
        let words = others.map(|tool| format!("{} {}", tool.name(), tool.search()));
        let words = words.collect::<Vec<_>>().join(" ").to_lowercase();
        let mut count = 0;
        for word in words.split_whitespace() {
            assert_eq!(Some(first(word)), before(word), "{word}");
            count += 1;
        }
        assert!(count > 200, "{count}");
        for word in [
            "csv", "excel", "import", "sensor", "logger", "paste", "own data",
        ] {
            assert_eq!(first(word), NAME, "{word}");
        }
        // Enter takes the next one if the first cannot be used.
        assert_eq!(found(&toolbox.tools, "own curve").len(), 1);
    }

    #[test]
    fn a_tool_with_the_word_in_its_name_comes_first() {
        let toolbox = Toolbox::new(crate::tools::all);
        for (search, first) in [
            ("energy", "Energy"),
            ("momentum", "Collision"),
            ("formula", "Calculated column"),
            ("table", "Data table"),
            ("numbers", "Data table"),
            ("units", "Units and numbers"),
            ("grad", "Gradient and area"),
            ("rows", "Data table"),
            ("turn", "Turning"),
            ("lab", "Guided practical"),
            ("average", "Repeat runs"),
            ("action", "Camera correction"),
            ("label", "Trails and labels"),
        ] {
            let names: Vec<_> = found(&toolbox.tools, search)
                .iter()
                .map(|t| t.name())
                .collect();
            assert_eq!(names.first(), Some(&first), "{search}: {names:?}");
        }
    }

    /// Whoever types a word of another tool is led where they were led before there was
    /// "Spectrum". Only its own name is its own, and "Frequencies" is still in the list.
    #[test]
    fn spectrum_takes_no_word_from_another_tool() {
        let with = crate::tools::all();
        let mut without = crate::tools::all();
        without.retain(|tool| tool.key() != "spectrum");
        let first = |tools: &[Box<dyn Plugin>], word: &str| {
            let first = found(tools, word).first().map(|tool| tool.key());
            first.unwrap_or_else(|| panic!("{word} leads to no tool"))
        };
        let mut words = 0;
        for tool in &without {
            let text = format!("{} {} {}", tool.name(), tool.search(), tool.about());
            let text = text.to_lowercase();
            for word in text.split(|c: char| !c.is_alphanumeric() && c != '-') {
                if word.is_empty() || word == "spectrum" {
                    continue;
                }
                words += 1;
                assert_eq!(first(&with, word), first(&without, word), "{word}");
            }
        }
        assert!(words > 200, "{words}");
        assert_eq!(first(&with, "spectrum"), "spectrum");
        let all: Vec<_> = found(&with, "spectrum").iter().map(|t| t.key()).collect();
        assert_eq!(all, ["spectrum", "frequencies"]);
        for word in [
            "wavelength",
            "grating",
            "spectroscope",
            "hydrogen",
            "sodium",
        ] {
            assert_eq!(first(&with, word), "spectrum", "{word}");
        }
    }

    /// Enter takes the first, so a new tool must not come before the one that is meant.
    #[test]
    fn a_word_to_find_a_tool_by_leads_to_one_that_has_it() {
        let toolbox = Toolbox::new(crate::tools::all);
        let words = |tool: &dyn Plugin| -> Vec<String> {
            let words = format!("{} {}", tool.name(), tool.search()).to_lowercase();
            // Shorter ones are in the middle of many others.
            let words = words.split_whitespace().filter(|word| word.len() > 2);
            words.map(Into::into).collect()
        };
        for word in toolbox.tools.iter().flat_map(|tool| words(&**tool)) {
            let first = found(&toolbox.tools, &word)[0];
            let about = first.about().to_lowercase();
            // "corner" may lead to "corners".
            let begins = words(first).iter().any(|own| own.starts_with(&word));
            let has_it = begins || about.contains(&word);
            assert!(has_it, "{word}: {}", first.name());
        }
    }
}
