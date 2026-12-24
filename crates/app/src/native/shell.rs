//! Joins the window to the computer it runs on.

use super::files::{Dialogs, Question};
use super::quit::{WouldLose, ask_first};
use super::room;
use super::{Native, drawn};
use crate::model::Request;
use crate::ui::{Window, theme};
use eframe::CreationContext;
use eframe::egui::{Context, Ui, ViewportCommand};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Shell {
    window: Window,
    dialogs: Dialogs,
    would_lose: WouldLose,
    /// Whether the window has been made to fit the screen.
    fits: bool,
}

impl Shell {
    /// Start with a file, if one was given.
    pub fn new(cc: &CreationContext<'_>, file: Option<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
        theme::apply(ctx);
        let waker = ctx.clone();
        let engine = Native::new(Arc::new(move || waker.request_repaint()));
        let mut window = Window::new(Box::new(engine));
        window.watch(drawn::by(cc));
        if let Some(file) = file {
            window.desk.open_file(file);
        }
        // Opening a file takes away what was said before.
        if drawn::is_slow(cc) {
            window.draw_less();
        }
        let would_lose = WouldLose::default();
        ask_first(ctx, &would_lose);
        Self {
            window,
            dialogs: Dialogs::new(),
            would_lose,
            fits: false,
        }
    }

    /// A name to suggest for a file.
    fn name(&self, request: Request) -> String {
        let stem = |path: &Path| Some(path.file_stem()?.to_string_lossy().into_owned());
        let name = self.window.desk.session().and_then(|session| {
            if request == Request::AskWhereToSaveCopy {
                return Some(format!("{} copy", stem(session.file.as_ref()?)?));
            }
            stem(Path::new(&session.clip.name))
        });
        name.unwrap_or_else(|| "motion".into())
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.fits = self.fits || room::fit(ctx);
        self.dialogs.answer(&mut self.window.desk);
        self.window.exchange(ctx);
        for request in self.window.desk.take_requests() {
            if request == Request::Quit {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                let question = Question::new(request, &self.window.desk);
                self.dialogs.ask(question, &self.name(request), frame, ctx);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.window.desk.may_quit() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.window.desk.quit();
        }
        self.would_lose.set(!self.window.desk.may_quit());
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.window.ui(ui);
        self.would_lose.set(!self.window.desk.may_quit());
    }
}
