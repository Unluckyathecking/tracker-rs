//! Joins the window to the computer it runs on.

use super::files::Dialogs;
use super::keeper::{self, Keeper};
use super::look::Look;
use super::quit::{WouldLose, ask_first};
use super::room;
use super::taste::Taste;
use super::{Native, Wake};
use crate::model::Request;
use crate::tools;
use crate::ui::{Window, theme};
use eframe::egui::{Context, Ui, ViewportCommand};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Shell {
    window: Window,
    dialogs: Dialogs,
    would_lose: WouldLose,
    /// Whether the window has been made to fit the screen.
    fits: bool,
    keeper: Keeper,
    look: Look,
    taste: Taste,
}

impl Shell {
    /// Start with a file, if one was given.
    pub fn new(ctx: &Context, file: Option<PathBuf>) -> Self {
        theme::apply(ctx);
        let waker = ctx.clone();
        let wake: Wake = Arc::new(move || waker.request_repaint());
        let copies = keeper::folder();
        // Beside the copies, as their folder is for nothing else.
        let beside = |name| copies.as_ref().map(|copies| copies.with_file_name(name));
        let look = Look::new(ctx, beside("look"));
        let taste = Taste::new(beside("numbers"));
        let keeper = Keeper::new(copies, wake.clone());
        let engine = Native::new(wake);
        let mut window = Window::with_tools(Box::new(engine), tools::all);
        if let Some(file) = file {
            window.desk.open_file(file);
        }
        let would_lose = WouldLose::default();
        ask_first(ctx, &would_lose);
        Self {
            window,
            dialogs: Dialogs::new(),
            would_lose,
            fits: false,
            keeper,
            look,
            taste,
        }
    }

    /// Whatever may just have changed, let those know who have to.
    fn pass_on(&mut self) {
        self.keeper.follow(&mut self.window.desk);
        self.would_lose.set(!self.window.desk.may_quit());
    }

    /// A name to suggest for a file.
    fn name(&self, request: Request) -> String {
        let stem = |path: &Path| Some(path.file_stem()?.to_string_lossy().into_owned());
        let name = self.window.desk.session().and_then(|session| {
            if request == Request::AskWhereToSaveCopy {
                return Some(format!("{} copy", stem(session.file.as_ref()?)?));
            }
            // The old file has the name that the user knows.
            if let Some(report) = self.window.desk.report() {
                return stem(Path::new(&report.file));
            }
            stem(Path::new(&session.clip.name))
        });
        name.unwrap_or_else(|| "motion".into())
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.fits = self.fits || room::fit(ctx);
        self.look.follow(ctx);
        self.taste.follow();
        self.dialogs.answer(&mut self.window.desk);
        self.window.exchange(ctx);
        for question in self.dialogs.next(&mut self.window.desk) {
            if question.request == Request::Quit {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                let name = self.name(question.request);
                self.dialogs.ask(question, &name, frame, ctx);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.window.desk.may_quit() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.window.desk.quit();
        }
        self.pass_on();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.window.ui(ui);
        self.pass_on();
    }

    /// The copy of what has been saved after all is not needed the next time.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.window.finish();
        self.pass_on();
    }
}
