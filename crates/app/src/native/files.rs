//! File dialogs, without holding up the window.

use crate::model::{Desk, Request};
use crate::{NAME, PROJECT_ENDING};
use eframe::egui::Context;
use rfd::{AsyncFileDialog, FileHandle};
use std::path::PathBuf;
use std::pin::pin;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::task::{Poll, Wake};
use std::thread::{self, Thread};

/// Videos that the core reads.
const VIDEOS: [&str; 14] = [
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "mpg", "mpeg", "mts", "wmv", "flv", "ogv", "gif",
    "3gp",
];

/// Something asked in a dialog of the system.
#[derive(Clone, Copy, Debug)]
pub struct Question {
    request: Request,
    /// Counts the clips opened, as there may be another by the time of the answer.
    clip: u64,
}

impl Question {
    pub fn new(request: Request, desk: &Desk) -> Self {
        let clip = desk.opened();
        Self { request, clip }
    }

    /// Do what the user chose, if anything.
    pub fn answer(self, desk: &mut Desk, path: Option<PathBuf>) {
        let Some(path) = path else {
            desk.nothing_chosen();
            return;
        };
        let saves = [
            Request::AskWhereToSave,
            Request::AskWhereToSaveCopy,
            Request::AskWhereToPutTable,
            Request::AskWhereToShare,
        ];
        if saves.contains(&self.request) && self.clip != desk.opened() {
            return desk.refuse_to_save(
                "Not saved: the name was chosen for the clip that was open before.".into(),
            );
        }
        match self.request {
            Request::AskWhatToOpen | Request::AskForVideo => desk.open_file(path),
            Request::AskWhereToSave | Request::AskWhereToSaveCopy => {
                save(desk, path, PROJECT_ENDING, Desk::save_to)
            }
            Request::AskWhereToPutTable => save(desk, path, "csv", Desk::save_table_to),
            Request::AskWhereToShare => save(desk, path, PROJECT_ENDING, Desk::share_to),
            Request::Quit => {}
        }
    }
}

pub struct Dialogs {
    out: Sender<(Question, Option<PathBuf>)>,
    answers: Receiver<(Question, Option<PathBuf>)>,
    /// One at a time.
    open: bool,
}

impl Dialogs {
    pub fn new() -> Self {
        let (out, answers) = channel();
        Self {
            out,
            answers,
            open: false,
        }
    }

    /// Put a question. `name` is the clip's name without its ending.
    pub fn ask(&mut self, question: Question, name: &str, frame: &eframe::Frame, ctx: &Context) {
        if self.open {
            return;
        }
        self.open = true;
        let dialog = AsyncFileDialog::new().set_parent(frame);
        let all: Vec<&str> = VIDEOS.into_iter().chain([PROJECT_ENDING, "json"]).collect();
        // macOS needs dialogs to be made on this thread, but not waited for.
        match question.request {
            Request::AskWhatToOpen => {
                let dialog = dialog.add_filter("Videos and projects", &all);
                self.wait(question, dialog.pick_file(), ctx);
            }
            Request::AskForVideo => {
                let dialog = dialog.add_filter("Videos", &VIDEOS);
                self.wait(question, dialog.pick_file(), ctx);
            }
            Request::AskWhereToSave | Request::AskWhereToSaveCopy | Request::AskWhereToShare => {
                let dialog = dialog
                    .add_filter(format!("{NAME} project"), &[PROJECT_ENDING])
                    .set_file_name(format!("{name}.{PROJECT_ENDING}"));
                self.wait(question, dialog.save_file(), ctx);
            }
            Request::AskWhereToPutTable => {
                let dialog = dialog
                    .add_filter("Table for a spreadsheet", &["csv"])
                    .set_file_name(format!("{name}.csv"));
                self.wait(question, dialog.save_file(), ctx);
            }
            Request::Quit => self.open = false,
        }
    }

    fn wait(
        &self,
        question: Question,
        answer: impl Future<Output = Option<FileHandle>> + Send + 'static,
        ctx: &Context,
    ) {
        let (out, ctx) = (self.out.clone(), ctx.clone());
        let waiting = thread::Builder::new().spawn(move || {
            let path = block_on(answer).map(|file| file.path().to_owned());
            // The window may have closed meanwhile.
            let _ = out.send((question, path));
            ctx.request_repaint();
        });
        if waiting.is_err() {
            // As if nothing had been chosen, so that it can be tried again.
            let _ = self.out.send((question, None));
        }
    }

    /// Pass on what was chosen.
    pub fn answer(&mut self, desk: &mut Desk) {
        while let Ok((question, path)) = self.answers.try_recv() {
            self.open = false;
            question.answer(desk, path);
        }
    }
}

/// Save where the user chose. Some dialogs leave out the ending if the user does,
/// and then the file could not be opened again.
fn save(desk: &mut Desk, path: PathBuf, ending: &str, save: impl FnOnce(&mut Desk, PathBuf)) {
    let has_ending = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ending));
    if has_ending {
        return save(desk, path);
    }
    let mut name = path.into_os_string();
    name.push(format!(".{ending}"));
    let path = PathBuf::from(name);
    // The dialog has not asked whether to replace this one.
    if path.exists() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        desk.refuse_to_save(format!(
            "Not saved: there is already a file called {name}. Save again under another name."
        ));
        return;
    }
    save(desk, path);
}

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Wait for one future. That is all the dialogs need of an async runtime.
fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let waker = Arc::new(Unpark(thread::current())).into();
    let mut context = std::task::Context::from_waker(&waker);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => thread::park(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_name_without_its_ending_gets_one_but_replaces_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let saved = RefCell::new(Vec::new());
        let mut desk = Desk::default();
        let mut choose = |name: &str| {
            let to = |_: &mut Desk, path: PathBuf| saved.borrow_mut().push(path);
            save(&mut desk, folder.path().join(name), "csv", to);
            desk.problem.take()
        };
        for name in ["a.csv", "b", "fall 1.5 m", "C.CSV"] {
            assert_eq!(choose(name), None);
        }
        std::fs::write(folder.path().join("d.csv"), "").unwrap();
        let why = choose("d").expect("it is refused");
        assert!(
            why.starts_with("Not saved") && why.contains("d.csv"),
            "{why}"
        );
        // Here the dialog has asked.
        assert_eq!(choose("d.csv"), None);
        let names = ["a.csv", "b.csv", "fall 1.5 m.csv", "C.CSV", "d.csv"];
        assert_eq!(saved.take(), names.map(|name| folder.path().join(name)));
    }

    #[test]
    fn an_answer_from_another_thread_is_waited_for() {
        let mut started = false;
        let answer = block_on(std::future::poll_fn(move |context| {
            if started {
                return Poll::Ready(7);
            }
            started = true;
            let waker = context.waker().clone();
            thread::spawn(move || waker.wake());
            Poll::Pending
        }));
        assert_eq!(answer, 7);
    }
}
