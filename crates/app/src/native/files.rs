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

pub struct Dialogs {
    out: Sender<(Request, Option<PathBuf>)>,
    answers: Receiver<(Request, Option<PathBuf>)>,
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
    pub fn ask(&mut self, request: Request, name: &str, frame: &eframe::Frame, ctx: &Context) {
        if self.open {
            return;
        }
        self.open = true;
        let dialog = AsyncFileDialog::new().set_parent(frame);
        let all: Vec<&str> = VIDEOS.into_iter().chain([PROJECT_ENDING, "json"]).collect();
        // macOS needs dialogs to be made on this thread, but not waited for.
        match request {
            Request::AskWhatToOpen => {
                let dialog = dialog.add_filter("Videos and projects", &all);
                self.wait(request, dialog.pick_file(), ctx);
            }
            Request::AskForVideo => {
                let dialog = dialog.add_filter("Videos", &VIDEOS);
                self.wait(request, dialog.pick_file(), ctx);
            }
            Request::AskWhereToSave | Request::AskWhereToSaveCopy => {
                let dialog = dialog
                    .add_filter(format!("{NAME} project"), &[PROJECT_ENDING])
                    .set_file_name(format!("{name}.{PROJECT_ENDING}"));
                self.wait(request, dialog.save_file(), ctx);
            }
            Request::AskWhereToPutTable => {
                let dialog = dialog
                    .add_filter("Table for a spreadsheet", &["csv"])
                    .set_file_name(format!("{name}.csv"));
                self.wait(request, dialog.save_file(), ctx);
            }
            Request::Quit => self.open = false,
        }
    }

    fn wait(
        &self,
        request: Request,
        answer: impl Future<Output = Option<FileHandle>> + Send + 'static,
        ctx: &Context,
    ) {
        let (out, ctx) = (self.out.clone(), ctx.clone());
        let waiting = thread::Builder::new().spawn(move || {
            let path = block_on(answer).map(|file| file.path().to_owned());
            // The window may have closed meanwhile.
            let _ = out.send((request, path));
            ctx.request_repaint();
        });
        if waiting.is_err() {
            // As if nothing had been chosen, so that it can be tried again.
            let _ = self.out.send((request, None));
        }
    }

    /// Pass on what was chosen.
    pub fn answer(&mut self, desk: &mut Desk) {
        while let Ok((request, path)) = self.answers.try_recv() {
            self.open = false;
            let Some(path) = path else {
                desk.nothing_chosen();
                continue;
            };
            match request {
                Request::AskWhatToOpen | Request::AskForVideo => desk.open_file(path),
                Request::AskWhereToSave | Request::AskWhereToSaveCopy => {
                    save(desk, path, PROJECT_ENDING, Desk::save_to)
                }
                Request::AskWhereToPutTable => save(desk, path, "csv", Desk::save_table_to),
                Request::Quit => {}
            }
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
        desk.nothing_chosen();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        desk.notice = Some(format!("Not saved: there is already a file called {name}."));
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
            desk.notice.take()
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
