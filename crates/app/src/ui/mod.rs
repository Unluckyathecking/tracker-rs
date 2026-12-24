//! Everything that is drawn.
//!
//! Each part draws one piece of the model and turns what the user does into calls
//! on it. Nothing here waits for anything.

mod canvas;
mod chart;
mod cross;
mod dialogs;
mod header;
mod keys;
mod overlay;
mod prompt;
mod remarks;
mod results;
mod screen;
mod sight;
mod signs;
pub mod theme;
mod timeline;
mod toolbox;
mod touch;
mod units;
mod video;
mod view;
mod welcome;
mod widgets;

pub use canvas::{Canvas, Grip};

use crate::model::{Aim, Desk, Engine, Pictures, Session, Step};
use crate::tools::{self, Plugin};
use dialogs::Dialog;
use eframe::egui::{CentralPanel, Color32, Context, Frame, Panel, Ui};
use screen::Screen;
pub use sight::WhenDrawn;
use toolbox::Toolbox;

/// What someone should know whose computer has no fast graphics.
const DRAWS_SLOWLY: &str = "This computer draws slowly, so the window may lag behind. A click \
    counts only if the picture on the screen is up to date. If one is not used, the window \
    says so.";

pub struct Window {
    pub desk: Desk,
    engine: Box<dyn Engine>,
    pictures: Pictures,
    screen: Screen,
    when_drawn: Option<WhenDrawn>,
    is_slow: bool,
    dialog: Option<Dialog>,
    tools: Toolbox,
    /// Which opened clip the screen belongs to.
    clip: u64,
}

impl Window {
    pub fn new(engine: Box<dyn Engine>) -> Self {
        Self::with_tools(engine, tools::all)
    }

    /// With other tools than those in the list. `make` is called for each clip.
    pub fn with_tools(engine: Box<dyn Engine>, make: fn() -> Vec<Box<dyn Plugin>>) -> Self {
        Self {
            desk: Desk::default(),
            engine,
            pictures: Pictures::default(),
            screen: Screen::default(),
            when_drawn: None,
            is_slow: false,
            dialog: None,
            tools: Toolbox::new(make),
            clip: 0,
        }
    }

    /// Find out when what is drawn reaches the screen. Otherwise it is taken to be
    /// there at once.
    pub fn watch(&mut self, when_drawn: WhenDrawn) {
        self.when_drawn = Some(when_drawn);
        self.screen = Screen::new(self.when_drawn, self.is_slow);
    }

    /// Spare a computer that is slow to draw, by showing less detail, and say once that
    /// it is slow. All that is measured still uses the video as it is.
    pub fn draw_less(&mut self) {
        self.is_slow = true;
        self.screen = Screen::new(self.when_drawn, self.is_slow);
        self.desk.problem = Some(DRAWS_SLOWLY.into());
    }

    /// Whether there is a picture to look at yet.
    pub fn is_showing_picture(&self) -> bool {
        self.screen.shown().is_some()
    }

    /// Whether the person can see the picture asked for.
    pub fn is_up_to_date(&self) -> bool {
        let session = self.desk.session();
        session.is_some_and(|s| self.screen.sight.now(s).is_some())
    }

    /// Take in news from the background and send it new work.
    pub fn exchange(&mut self, ctx: &Context) {
        let aim = self.desk.session().map_or(Aim::Nothing, Session::aim);
        self.screen.sight.begin(aim);
        self.desk.exchange(&mut *self.engine, &mut self.pictures);
        if self.clip != self.desk.opened() {
            self.clip = self.desk.opened();
            self.screen = Screen::new(self.when_drawn, self.is_slow);
            self.tools.reset();
        }
        self.tell_tools();
        if let Some(session) = self.desk.session_mut()
            && session.is_playing()
        {
            let seconds = f64::from(ctx.input(|i| i.stable_dt));
            session.tick(seconds, self.screen.is_ready(session.frame()));
            ctx.request_repaint();
        }
        if let Some(session) = self.desk.session() {
            self.screen.update(ctx, session, &self.pictures);
            self.screen.sight.note(session);
            if let Some(job) = self.pictures.next(session) {
                self.engine.start(job);
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.take_files(ui);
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
        let asking = self.dialog.is_some()
            || self.desk.changed().is_some()
            || self.desk.leaving().is_some()
            || self.desk.missing().is_some();
        dialogs::show(ui.ctx(), &mut self.desk, &mut self.dialog, &mut self.tools);
        if !asking {
            let (dialog, tools) = (&mut self.dialog, &mut self.tools);
            keys::act(
                ui.ctx(),
                &mut self.desk,
                dialog,
                tools,
                &mut self.screen.sight,
            );
        }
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
        timeline::show(ui, session, &self.screen);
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
        } else if session.step() == Step::Graph {
            Panel::right("graph")
                .frame(card)
                .default_size(0.5 * width)
                .size_range(300.0_f32.min(0.5 * width)..=(width - 240.0).max(0.5 * width))
                .show(ui, |ui| chart::show(ui, session, &mut self.screen));
            if theme::is_short(ui) && session.left_out().is_some() {
                let card = Frame::new().fill(theme::palette(ui).panel).inner_margin(4);
                Panel::bottom("left out")
                    .frame(card)
                    .show(ui, |ui| results::left_out(ui, session));
            }
        }
        let surround = Color32::from_rgb(0x0B, 0x10, 0x12);
        CentralPanel::default()
            .frame(Frame::new().fill(surround).inner_margin(6))
            .show(ui, |ui| {
                video::show(ui, session, &mut self.screen, &mut self.tools)
            });
    }

    fn take_files(&mut self, ui: &Ui) {
        let (over, dropped) = ui.input(|i| {
            let path = i.raw.dropped_files.first().map(|f| f.path().to_owned());
            (!i.raw.hovered_files.is_empty(), path)
        });
        if let Some(path) = dropped {
            self.desk.open_file(path);
        } else if over {
            welcome::drop_here(ui);
        }
    }
}
