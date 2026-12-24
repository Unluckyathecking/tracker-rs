//! The tools of the list in the window: finding one, using it and leaving it.

use super::canvas::Canvas;
use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use crate::model::Session;
use crate::tools::{Plugin, Touch};
use eframe::egui::{Button, Key, RichText, ScrollArea, TextEdit, Ui, vec2};
use std::cell::Cell;
use tracker_core::geom::Point;

pub struct Toolbox {
    make: fn() -> Vec<Box<dyn Plugin>>,
    /// In the order of their names.
    tools: Vec<Box<dyn Plugin>>,
    /// The key of the one that was last told that it is in use.
    told: Option<&'static str>,
    /// The state of the project that the columns are from.
    columns_of: Option<u64>,
    /// The same for the remarks.
    remarks_of: Option<u64>,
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
            remarks_of: None,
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
                self.remarks_of = None;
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
        if self.columns_of != Some(session.revision()) {
            let columns = self.tools.iter().flat_map(|tool| tool.columns(session));
            let columns = columns.collect();
            session.set_tool_columns(columns);
            self.columns_of = Some(session.revision());
        }
        self.ask_for_remarks(session);
    }

    fn ask_for_remarks(&mut self, session: &mut Session) {
        // Half of a motion can look like something else.
        let marks = session.tool().is_some() && session.in_hand().is_none();
        if marks || !session.is_settled() {
            if self.remarks_of.take().is_some() {
                session.set_tool_remarks(Vec::new());
            }
            return;
        }
        if session.is_moving() || self.remarks_of == Some(session.revision()) {
            return;
        }
        let remarks = self.tools.iter_mut().flat_map(|tool| tool.remarks(session));
        let remarks = remarks.collect();
        session.set_tool_remarks(remarks);
        self.remarks_of = Some(session.revision());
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

    /// Before the list is shown.
    pub fn open(&mut self) {
        self.search.clear();
        self.is_new = true;
    }

    /// The list of tools and the box to search in. Returns whether one was chosen.
    pub fn choose(&mut self, ui: &mut Ui, session: &mut Session) -> bool {
        ui.heading("Tools");
        let field = TextEdit::singleline(&mut self.search)
            .hint_text("Type a name, or what you want to do")
            .desired_width(f32::INFINITY);
        let field = ui.add(field).accessible_name("Find a tool");
        if std::mem::take(&mut self.is_new) {
            field.request_focus();
        }
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut chosen = None;
        let room = (ui.ctx().content_rect().height() - 230.0).max(80.0);
        // Or it grows for a few frames, and its buttons move.
        let list = ScrollArea::vertical()
            .max_height(room)
            .min_scrolled_height(room);
        list.show(ui, |ui| {
            let found = self
                .tools
                .iter()
                .filter(|tool| fits(&***tool, &self.search));
            let mut none = true;
            for tool in found {
                none = false;
                let why = why_not(&**tool, session);
                let can_use = why.is_none();
                // Enter takes the first that can be used.
                if row(ui, &**tool, why) || (entered && can_use && chosen.is_none()) {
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

/// Whether every word looked for is somewhere in what the tool says about itself.
fn fits(tool: &dyn Plugin, search: &str) -> bool {
    let all = format!("{} {} {}", tool.name(), tool.search(), tool.about()).to_lowercase();
    let search = search.to_lowercase();
    search.split_whitespace().all(|word| all.contains(word))
}

/// A button, with what it is for or why it is greyed out under it.
fn row(ui: &mut Ui, tool: &dyn Plugin, why: Option<String>) -> bool {
    let size = vec2(ui.available_width(), 0.0);
    let button = Button::new(tool.name()).min_size(size);
    let clicked = ui.add_enabled(why.is_none(), button).clicked();
    let p = palette(ui);
    let (text, ink) = match why {
        Some(why) => (why, p.on_alert),
        None => (tool.about().to_owned(), p.weak),
    };
    ui.label(RichText::new(text).size(13.0).color(ink));
    ui.add_space(4.0);
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Tool, testing};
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

    /// Says how often it has been asked for remarks.
    #[derive(Default)]
    struct Counter(usize);

    impl Plugin for Counter {
        fn key(&self) -> &'static str {
            "counter"
        }

        fn name(&self) -> &'static str {
            "Counter"
        }

        fn about(&self) -> &'static str {
            "It counts."
        }

        fn remarks(&mut self, _: &Session) -> Vec<String> {
            self.0 += 1;
            vec![format!("Asked {} times.", self.0)]
        }
    }

    /// Working out a remark can take a while, and half of a motion can mislead it.
    #[test]
    fn remarks_are_asked_for_once_after_each_change_but_not_in_the_middle_of_one() {
        let mut tools = Toolbox::new(|| vec![Box::<Counter>::default()]);
        let mut session = testing::session();
        let mut told = |session: &mut Session| {
            tools.catch_up(session);
            tools.catch_up(session);
            session
                .warnings()
                .into_iter()
                .find(|w| w.starts_with("Asked"))
        };
        let times = |n: usize| Some(format!("Asked {n} times."));
        assert_eq!(told(&mut session), times(1));
        for angle in [0.1, 0.2] {
            session.turn_axes(angle);
            assert_eq!(told(&mut session), times(1));
        }
        session.settle();
        assert_eq!(told(&mut session), times(2));
        session.use_tool(Some(Tool::Mark));
        assert_eq!(told(&mut session), None);
        session.use_tool(None);
        assert_eq!(told(&mut session), times(3));
    }

    #[test]
    fn a_tool_is_found_by_any_of_its_words() {
        let tools = crate::tools::all();
        let found = |search: &str| {
            tools
                .iter()
                .any(|t| t.key() == "tape" && fits(&**t, search))
        };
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
}
