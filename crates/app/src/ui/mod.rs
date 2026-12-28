//! Everything that is drawn.
//!
//! Each part draws one piece of the model and turns what the user does into calls
//! on it. Nothing here waits for anything.

mod along;
mod asking;
mod brought;
mod canvas;
mod chart;
mod dialogs;
mod distance;
mod dots;
mod edition;
mod given;
mod header;
mod keys;
mod length_line;
mod lens;
pub mod limits;
mod lines;
mod looker;
mod looks;
mod objects;
mod on_graph;
mod on_show;
mod overlay;
mod playing;
mod plugin;
mod prompt;
mod question;
mod remarks;
mod results;
mod save_graph;
mod scatter;
mod screen;
mod shown;
mod signs;
mod speed;
mod stack;
pub mod theme;
mod timeline;
mod times;
mod to_check;
mod toolbox;
mod touch;
mod trail;
mod trim;
mod units;
mod video;
mod view;
mod welcome;
mod which_pictures;
mod widgets;
mod zoom;

// What a tool is, and all that tools may use from here besides `theme` and `limits`. Keep it small.
pub use along::{at_limits, choose_colour, choose_width, small_graph, small_graph_height};
pub use asking::is_covered;
pub use canvas::{Canvas, Grip};
pub use chart::{is_clear_of_ends, number as number_on_axis, steps};
pub use dots::points;
pub use lines::dashed;
pub use looker::Looker;
pub use looks::colour as object_colour;
pub use objects::short_name;
pub use on_graph::GraphCanvas;
pub use on_show::Along;
pub use plugin::{CallBack, GraphLine, Pasted, Plugin, Touch};
pub use remarks::{Headline, say};
pub use results::unbroken;
pub use scatter::{Placed, Scatter};
pub use units::menu as unit_menu;
pub use widgets::{fits, is_meant, main_button, main_button_if, seen};

use crate::model::{Aim, Desk, Engine, Painted, Pictures, Session, Step, Tool};
use dialogs::Dialog;
use eframe::egui::{CentralPanel, Color32, Context, Frame, Panel, Ui};
use screen::Screen;
use std::time::Duration;
use toolbox::Toolbox;
use tracker_core::notation::{self, Units};
use tracker_core::video::is_picture;

/// For a next frame so late that no time can say it.
const LONGEST: Duration = Duration::from_secs(3600);

pub struct Window {
    pub desk: Desk,
    engine: Box<dyn Engine>,
    pictures: Pictures,
    screen: Screen,
    dialog: Option<Dialog>,
    tools: Toolbox,
    /// Which opened clip the screen belongs to.
    clip: u64,
    /// When it was last drawn, on the window's own clock.
    drawn: Option<f64>,
}

impl Window {
    /// `make` gives the tools, and is called for each clip.
    pub fn with_tools(engine: Box<dyn Engine>, make: fn() -> Vec<Box<dyn Plugin>>) -> Self {
        Self {
            desk: Desk::default(),
            engine,
            pictures: Pictures::default(),
            screen: Screen::default(),
            dialog: None,
            tools: Toolbox::new(make),
            clip: 0,
            drawn: None,
        }
    }

    /// Whether there is a picture to look at yet.
    pub fn is_showing_picture(&self) -> bool {
        self.screen.shown().is_some()
    }

    /// Whether the picture on show is the one asked for.
    pub fn is_up_to_date(&self) -> bool {
        let session = self.desk.session();
        session.is_some_and(|s| self.screen.is_ready(s.frame()))
    }

    /// Take in news from the background and send it new work.
    pub fn exchange(&mut self, ctx: &Context) {
        self.desk.exchange(&mut *self.engine, &mut self.pictures);
        match self.desk.session_mut() {
            Some(session) => session.follow_notation(),
            None => notation::set_units(Units::default()),
        }
        if self.clip != self.desk.opened() {
            self.clip = self.desk.opened();
            self.screen = Screen::default();
            self.tools.reset();
            if self.desk.report().is_some() {
                self.dialog = Some(Dialog::Brought { details: false });
            }
        }
        self.tell_tools();
        // Also while nothing plays, as the first frame is on show from the drawing in which
        // it was started.
        let now = ctx.input(|i| i.time);
        let seconds = now - self.drawn.replace(now).unwrap_or(now);
        if let Some(session) = self.desk.session_mut()
            && session.is_playing()
        {
            session.tick(seconds, self.screen.is_ready(session.frame()));
        }
        if let Some(session) = self.desk.session_mut()
            && let Some(job) = session.next_look(&self.pictures)
        {
            self.engine.start(job);
        }
        if let Some(session) = self.desk.session_mut() {
            self.screen.update(ctx, session, &self.pictures);
            if let Some(job) = session.next_painting(ctx.input(|i| i.time)) {
                self.engine.start(job);
            }
            // Two at once would keep the one that is waited for back.
            if !matches!(session.painting(session.frame()), Painted::Awaited)
                && let Some(job) = self.pictures.next(session)
            {
                self.engine.start(job);
            }
            if let Some(due) = session.next_due() {
                let is_late = !self.screen.is_ready(session.frame());
                let wait = if is_late { 0.0 } else { due };
                ctx.request_repaint_after(Duration::try_from_secs_f64(wait).unwrap_or(LONGEST));
            }
        }
    }

    /// Finish what is being written, and hear what came of it. For just before the
    /// program ends.
    pub fn finish(&mut self) {
        self.desk.exchange(&mut *self.engine, &mut self.pictures);
        self.engine.finish();
        self.desk.exchange(&mut *self.engine, &mut self.pictures);
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.take_files(ui);
        // Drawing it closes it, and does not take the key.
        let has_menu = asking::is_covered(ui.ctx());
        let was_typing = ui.ctx().text_edit_focused();
        self.screen.watch_press(ui.ctx());
        keys::drop_held(ui.ctx());
        self.take_pastes(ui);
        zoom::take_keys(ui.ctx(), &mut self.screen);
        widgets::watch_clicks(ui.ctx());
        if theme::is_short(ui) {
            theme::tighten(ui);
        }
        header::show(ui, &mut self.desk, &mut self.dialog, &mut self.tools);
        if self.desk.session_mut().is_some() {
            prompt::show(ui, &mut self.desk, &mut self.screen, &self.tools);
            self.work(ui);
        } else {
            welcome::show(ui, &mut self.desk);
        }
        keys::quit(ui.ctx(), &mut self.desk);
        if std::mem::take(&mut self.screen.wants_times) {
            self.dialog = Some(Dialog::Times);
        }
        let asking = self.dialog.is_some()
            || self.desk.changed().is_some()
            || self.desk.leaving().is_some()
            || self.desk.missing().is_some()
            || self.desk.wanted().is_some()
            || self.desk.pictures_offered().is_some()
            || !self.desk.offered().is_empty();
        dialogs::show(ui.ctx(), &mut self.desk, &mut self.dialog, &mut self.tools);
        widgets::mark_typing(ui);
        if has_menu {
            keys::drop_escape(ui.ctx());
        }
        if was_typing {
            keys::drop_enter(ui.ctx());
        }
        if !asking {
            if let Some(session) = self.desk.session_mut() {
                asking::answer(ui.ctx(), session, &self.screen);
            }
            let (dialog, tools) = (&mut self.dialog, &mut self.tools);
            // A key that has just closed what was in front was meant for that.
            let is_covered = has_menu || asking::is_covered(ui.ctx());
            keys::act(
                ui.ctx(),
                &mut self.desk,
                dialog,
                tools,
                &mut self.screen,
                is_covered,
            );
        }
        asking::watch_keyboard(ui.ctx(), &mut self.screen, !asking);
        let is_covered = asking || asking::is_covered(ui.ctx());
        let to_judge = self.desk.session().filter(|_| !is_covered);
        let to_judge = to_judge.and_then(Session::place_to_judge);
        self.screen.watch_place(ui.ctx(), to_judge);
        self.tell_tools();
    }

    /// Before anything can be saved, so that a table never holds old columns.
    fn tell_tools(&mut self) {
        if let Some(session) = self.desk.session_mut() {
            self.tools.catch_up(session);
        }
    }

    /// The video, the tape, and the graph once there is one.
    fn work(&mut self, ui: &mut Ui) {
        let Some(session) = self.desk.session_mut() else {
            return;
        };
        let mut wish = None;
        timeline::show(ui, session, &mut self.screen);
        to_check::bar(ui, session, &self.screen);
        let width = ui.available_width();
        let margin = if theme::is_short(ui) { 5 } else { 12 };
        let card = Frame::new()
            .fill(theme::palette(ui).panel)
            .inner_margin(margin);
        if self.tools.has_panel(session) {
            Panel::right("tool")
                .frame(card)
                .default_size(300.0_f32.min(0.45 * width))
                .size_range(200.0..=0.6 * width)
                .show(ui, |ui| self.tools.panel(ui, session));
        } else if session.step() == Step::Graph || is_marking(session) {
            // Before the first point too, or the video would move from under the next click.
            Panel::right("graph")
                .frame(card)
                .default_size(0.5 * width)
                .size_range(300.0_f32.min(0.5 * width)..=(width - 240.0).max(0.5 * width))
                .show(ui, |ui| {
                    wish = chart::show(ui, session, &mut self.screen, &mut self.tools);
                });
            if theme::is_short(ui) && self.tools.takes_graph(session) {
                // Under the graph they would take the room that it needs.
                let card = Frame::new().fill(theme::palette(ui).panel).inner_margin(4);
                let height = 0.55 * ui.available_height();
                Panel::bottom("readings")
                    .frame(card)
                    .show(ui, |ui| self.tools.readings(ui, session, height));
            } else if theme::is_small(ui) {
                let card = Frame::new().fill(theme::palette(ui).panel).inner_margin(4);
                Panel::bottom("left out")
                    .frame(card)
                    .show(ui, |ui| results::beside_graph(ui, session, &self.screen));
            } else if theme::is_short(ui) && (session.left_out().is_some() || is_marking(session)) {
                let card = Frame::new().fill(theme::palette(ui).panel).inner_margin(4);
                Panel::bottom("left out")
                    .frame(card)
                    .show(ui, |ui| results::left_out(ui, session));
            }
        }
        edition::bar(ui, session, &self.screen);
        let surround = Color32::from_rgb(0x0B, 0x10, 0x12);
        CentralPanel::default()
            .frame(Frame::new().fill(surround).inner_margin(6))
            .show(ui, |ui| {
                video::show(ui, session, &mut self.screen, &mut self.tools)
            });
        if let Some(wish) = wish {
            save_graph::grant(wish, ui.ctx(), &mut self.desk, &mut self.tools);
        }
    }

    /// Offer what is pasted to the tool in use, before any box takes it.
    fn take_pastes(&mut self, ui: &Ui) {
        let (is_typing, is_covered) = (
            ui.ctx().text_edit_focused(),
            self.dialog.is_some() || asking::is_covered(ui.ctx()),
        );
        let session = self.desk.session_mut().filter(|_| !is_covered);
        let Some(session) = session.filter(|session| session.in_hand().is_some()) else {
            widgets::keep_pastes(ui, widgets::is_short_paste);
            return;
        };
        widgets::keep_pastes(ui, |text| {
            match self.tools.paste(session, text, is_typing) {
                Pasted::Usual => widgets::is_short_paste(text),
                Pasted::ToBox => true,
                Pasted::Taken => false,
            }
        });
    }

    fn take_files(&mut self, ui: &Ui) {
        let (over, dropped) = ui.input(|i| {
            let paths = i.raw.dropped_files.iter().map(|f| f.path().to_owned());
            (!i.raw.hovered_files.is_empty(), paths.collect::<Vec<_>>())
        });
        if !dropped.is_empty() {
            // Only pictures belong together.
            let is_run = dropped.iter().all(|path| is_picture(path));
            let dropped = if is_run {
                dropped
            } else {
                dropped[..1].to_vec()
            };
            self.desk.open_files(dropped);
        } else if over {
            welcome::drop_here(ui);
        }
    }
}

/// Whether each click on the video puts a point.
fn is_marking(session: &Session) -> bool {
    session.aim() == Aim::Object(Tool::Mark)
}
