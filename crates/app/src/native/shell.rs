//! Joins the window to the computer it runs on.

use super::Native;
use super::files::{Dialogs, Question};
use crate::model::Request;
use crate::ui::{Window, theme};
use eframe::egui::{Context, Ui, ViewportCommand};
use std::path::PathBuf;
use std::sync::Arc;

pub struct Shell {
    window: Window,
    dialogs: Dialogs,
}

impl Shell {
    /// Start with a file, if one was given.
    pub fn new(ctx: &Context, file: Option<PathBuf>) -> Self {
        theme::apply(ctx);
        let waker = ctx.clone();
        let engine = Native::new(Arc::new(move || waker.request_repaint()));
        let mut window = Window::new(Box::new(engine));
        if let Some(file) = file {
            window.desk.open_file(file);
        }
        Self {
            window,
            dialogs: Dialogs::new(),
        }
    }

    fn name(&self) -> String {
        let session = self.window.desk.session();
        let name = session.map(|s| PathBuf::from(&s.clip.name));
        name.and_then(|n| Some(n.file_stem()?.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "motion".into())
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.dialogs.answer(&mut self.window.desk);
        self.window.exchange(ctx);
        for request in self.window.desk.take_requests() {
            if request == Request::Quit {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                let question = Question::new(request, &self.window.desk);
                self.dialogs.ask(question, &self.name(), frame, ctx);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.window.desk.may_quit() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.window.desk.quit();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.window.ui(ui);
    }
}
