//! File dialogs, without holding up the window.

use crate::model::{Desk, Request, TableFile, Work};
use crate::{NAME, PROJECT_ENDING};
use eframe::egui::Context;
use rfd::{AsyncFileDialog, FileHandle};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::task::{Poll, Wake};
use std::thread::{self, Thread};
use tracker_core::export::{Format, PictureFormat};
use tracker_core::import;
use tracker_core::sheet::MOST_BYTES;
use tracker_core::video::PICTURES;

/// Videos that the core reads.
const VIDEOS: [&str; 14] = [
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "mpg", "mpeg", "mts", "wmv", "flv", "ogv", "gif",
    "3gp",
];

/// Text with columns, as spreadsheets and loggers write it.
const TABLES: [&str; 5] = ["csv", "tsv", "txt", "dat", "tab"];

/// Something asked in a dialog of the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    pub request: Request,
    /// Counts the clips opened, as there may be another by the time of the answer.
    clip: u64,
}

impl Question {
    pub fn new(request: Request, desk: &Desk) -> Self {
        let clip = desk.opened();
        Self { request, clip }
    }

    /// Do what the user chose, if anything.
    pub fn answer(self, desk: &mut Desk, paths: impl IntoIterator<Item = PathBuf>) {
        let paths: Vec<PathBuf> = paths.into_iter().collect();
        let Some(path) = paths.first().cloned() else {
            desk.nothing_chosen();
            return;
        };
        if self.request.is_to_save() && self.clip != desk.opened() {
            return desk.refuse_name_for(self.clip);
        }
        match self.request {
            Request::AskWhatToOpen | Request::AskForFolder => desk.open_files(paths),
            Request::AskForVideo => desk.open_file(path),
            Request::AskForAnother => desk.open_others(paths),
            // The tool that asked went with its clip.
            Request::AskForTable(_) if self.clip != desk.opened() => {}
            Request::AskForTable(tool) => {
                desk.work_for_tool(Work::new(tool, move |_, _| Ok(table_in(&path))));
            }
            Request::AskWhereToSave | Request::AskWhereToSaveCopy => {
                save(desk, path, PROJECT_ENDING, Desk::save_to)
            }
            Request::AskWhereToPutTable(format) => {
                // Someone who types the ending of another format wants that one.
                let format = Format::of(&path).unwrap_or(format);
                save(desk, path, format.ending, Desk::save_table_to)
            }
            Request::AskWhereToPutPicture(format, number) => {
                let format = PictureFormat::of(&path).unwrap_or(format);
                let put = |desk: &mut Desk, to| desk.save_picture_to(number, to);
                save(desk, path, format.ending, put)
            }
            Request::AskWhereToPutToolTable(format, _, number) => {
                let format = Format::of(&path).unwrap_or(format);
                let put = |desk: &mut Desk, to| desk.save_tool_table_to(number, to);
                save(desk, path, format.ending, put)
            }
            Request::Quit => {}
        }
    }
}

pub struct Dialogs {
    out: Sender<(Question, Vec<PathBuf>)>,
    answers: Receiver<(Question, Vec<PathBuf>)>,
    /// One at a time.
    open: Option<Question>,
}

impl Dialogs {
    pub fn new() -> Self {
        let (out, answers) = channel();
        Self {
            out,
            answers,
            open: None,
        }
    }

    /// The questions to put now. One about where the work goes waits for a dialog that
    /// asks something else, as the user would think that it is being saved.
    pub fn next(&self, desk: &mut Desk) -> Vec<Question> {
        let mut now = Vec::new();
        for request in desk.take_requests() {
            let question = Question::new(request, desk);
            let is_other = self.open.is_some_and(|open| open != question);
            if is_other && request.asks_for_work() {
                desk.request(request);
            } else {
                now.push(question);
            }
        }
        now
    }

    /// Put a question. `name` is the clip's name without its ending.
    pub fn ask(&mut self, question: Question, name: &str, frame: &eframe::Frame, ctx: &Context) {
        if self.open.is_some() {
            return;
        }
        self.open = Some(question);
        let dialog = AsyncFileDialog::new().set_parent(frame);
        // macOS needs dialogs to be made on this thread, but not waited for.
        match question.request {
            Request::AskWhatToOpen | Request::AskForVideo | Request::AskForAnother => {
                let (name, endings) = to_open(question.request);
                let dialog = dialog.add_filter(name, &endings);
                // Several pictures can be one clip.
                let files = dialog.pick_files();
                self.wait_for_all(question, files, ctx);
            }
            Request::AskForFolder => {
                self.wait(question, dialog.pick_folder(), ctx);
            }
            Request::AskForTable(_) => {
                let dialog = dialog.add_filter("Tables (.csv, .tsv, .txt)", &TABLES);
                self.wait(question, dialog.pick_file(), ctx);
            }
            Request::AskWhereToSave | Request::AskWhereToSaveCopy => {
                let dialog = dialog
                    .add_filter(format!("{NAME} project"), &[PROJECT_ENDING])
                    .set_file_name(format!("{name}.{PROJECT_ENDING}"));
                self.wait(question, dialog.save_file(), ctx);
            }
            Request::AskWhereToPutTable(format) => {
                // Only this one, as not every system changes the ending of the name, or
                // tells us, if another is chosen here.
                let dialog = dialog
                    .add_filter(format.name, &[format.ending])
                    .set_file_name(format!("{name}.{}", format.ending));
                self.wait(question, dialog.save_file(), ctx);
            }
            Request::AskWhereToPutPicture(format, _) => {
                let dialog = dialog
                    .add_filter(format.name, &[format.ending])
                    .set_file_name(format!("{name}.{}", format.ending));
                self.wait(question, dialog.save_file(), ctx);
            }
            Request::AskWhereToPutToolTable(format, what, _) => {
                let dialog = dialog
                    .add_filter(format.name, &[format.ending])
                    .set_file_name(format!("{name} {what}.{}", format.ending));
                self.wait(question, dialog.save_file(), ctx);
            }
            Request::Quit => self.open = None,
        }
    }

    fn wait(
        &self,
        question: Question,
        answer: impl Future<Output = Option<FileHandle>> + Send + 'static,
        ctx: &Context,
    ) {
        let all = async { answer.await.map(|file| vec![file]) };
        self.wait_for_all(question, all, ctx);
    }

    fn wait_for_all(
        &self,
        question: Question,
        answer: impl Future<Output = Option<Vec<FileHandle>>> + Send + 'static,
        ctx: &Context,
    ) {
        let (out, ctx) = (self.out.clone(), ctx.clone());
        let waiting = thread::Builder::new().spawn(move || {
            let files = block_on(answer).unwrap_or_default();
            let paths = files.iter().map(|file| file.path().to_owned());
            // The window may have closed meanwhile.
            let _ = out.send((question, paths.collect()));
            ctx.request_repaint();
        });
        if waiting.is_err() {
            // As if nothing had been chosen, so that it can be tried again.
            let _ = self.out.send((question, Vec::new()));
        }
    }

    /// Pass on what was chosen.
    pub fn answer(&mut self, desk: &mut Desk) {
        while let Ok((question, paths)) = self.answers.try_recv() {
            self.open = None;
            question.answer(desk, paths);
        }
    }
}

fn table_in(path: &Path) -> TableFile {
    // One byte more shows that it is too long, however long it is.
    let most = MOST_BYTES as u64 + 1;
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(most).read_to_end(&mut bytes));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    TableFile(match read {
        Ok(_) => Ok(bytes),
        Err(why) => Err(format!("{name} could not be read: {why}.")),
    })
}

/// Which files to offer.
fn to_open(request: Request) -> (&'static str, Vec<&'static str>) {
    let mut endings = VIDEOS.to_vec();
    endings.extend(PICTURES);
    if request == Request::AskForAnother {
        return ("Videos and pictures", endings);
    }
    if request == Request::AskWhatToOpen {
        endings.extend([PROJECT_ENDING, "json"]);
    }
    // The video may be inside one of these.
    endings.extend(import::FORMATS.iter().flat_map(|format| format.endings));
    ("Videos, pictures and projects", endings)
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
    use crate::model::testing::{followed, opened};
    use crate::model::{Engine, Job, Kind, News, Pictures, Way};
    use std::cell::RefCell;
    use tracker_core::export::{FORMATS, PICTURES as KINDS};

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
    fn projects_of_other_programs_are_offered_where_they_can_be_opened() {
        for (request, is_offered) in [
            (Request::AskWhatToOpen, true),
            (Request::AskForVideo, true),
            (Request::AskForAnother, false),
        ] {
            let (_, endings) = to_open(request);
            assert!(endings.contains(&"mp4"));
            assert_eq!(
                endings.contains(&PROJECT_ENDING),
                request == Request::AskWhatToOpen
            );
            for ending in ["trk", "trz"] {
                assert_eq!(endings.contains(&ending), is_offered, "{request:?}");
            }
        }
    }

    /// Has one clip to open, and remembers its jobs.
    struct Fake(Vec<Job>);

    impl Engine for Fake {
        fn start(&mut self, job: Job) {
            self.0.push(job);
        }

        fn news(&mut self) -> Option<News> {
            let is_first = self.0.is_empty();
            self.0.push(Job::StopOpening);
            is_first.then(|| News::Opened(Box::new(opened())))
        }
    }

    #[test]
    fn a_table_is_the_format_that_its_name_ends_with() {
        let folder = tempfile::tempdir().unwrap();
        for asked in FORMATS {
            let ending = asked.ending;
            for (typed, named) in [
                ("a.csv", "a.csv".to_owned()),
                ("a.XLSX", "a.XLSX".to_owned()),
                ("a", format!("a.{ending}")),
                ("fall 1.5 m", format!("fall 1.5 m.{ending}")),
            ] {
                let (mut desk, mut engine) = (Desk::default(), Fake(Vec::new()));
                desk.exchange(&mut engine, &mut Pictures::default());
                let question = Question::new(Request::AskWhereToPutTable(asked), &desk);
                question.answer(&mut desk, Some(folder.path().join(typed)));
                desk.exchange(&mut engine, &mut Pictures::default());
                let saved = engine.0.iter().find_map(|job| match job {
                    Job::SaveTable { table, to } => Some((table.format, to.clone())),
                    _ => None,
                });
                let (format, to) = saved.expect("the table is saved");
                assert_eq!(to, folder.path().join(named));
                assert_eq!(Format::of(&to), Some(format));
            }
        }
    }

    #[test]
    fn a_picture_is_the_kind_that_its_name_ends_with() {
        let folder = tempfile::tempdir().unwrap();
        let picture = followed(0..0).picture(true).unwrap();
        for asked in KINDS {
            let ending = asked.ending;
            for (typed, named) in [
                ("a.png", "a.png".to_owned()),
                ("a.SVG", "a.SVG".to_owned()),
                ("fall 1.5 m", format!("fall 1.5 m.{ending}")),
                ("a.csv", format!("a.csv.{ending}")),
            ] {
                let (mut desk, mut engine) = (Desk::default(), Fake(Vec::new()));
                desk.exchange(&mut engine, &mut Pictures::default());
                desk.ask_where_to_put(picture.clone(), asked);
                let request = desk.take_requests()[0];
                let question = Question::new(request, &desk);
                question.answer(&mut desk, Some(folder.path().join(typed)));
                desk.exchange(&mut engine, &mut Pictures::default());
                let saved = engine.0.iter().find_map(|job| match job {
                    Job::SavePicture { format, to, .. } => Some((*format, to.clone())),
                    _ => None,
                });
                let (format, to) = saved.expect("the picture is saved");
                assert_eq!(to, folder.path().join(named));
                assert_eq!(PictureFormat::of(&to), Some(format));
            }
        }
    }

    #[test]
    fn a_file_gets_the_graph_that_it_was_asked_for() {
        let folder = tempfile::tempdir().unwrap();
        let (mut desk, mut engine) = (Desk::default(), Fake(Vec::new()));
        desk.exchange(&mut engine, &mut Pictures::default());
        let mut dialogs = Dialogs::new();
        let ask = |desk: &mut Desk, kind| {
            let mut session = followed(0..0);
            session.draw(kind, Way::Up);
            let picture = session.picture(true).unwrap();
            desk.ask_where_to_put(picture.clone(), &KINDS[1]);
            picture
        };
        // The window goes on while the dialog is open, and the second question is dropped.
        let position = ask(&mut desk, Kind::Position);
        let first = dialogs.next(&mut desk)[0];
        dialogs.open = Some(first);
        let velocity = ask(&mut desk, Kind::Velocity);
        assert_ne!(position, velocity);
        let second = dialogs.next(&mut desk)[0];
        assert_ne!(first, second);
        let to = folder.path().join("position.svg");
        dialogs.out.send((first, vec![to.clone()])).unwrap();
        dialogs.answer(&mut desk);
        desk.exchange(&mut engine, &mut Pictures::default());
        let saved = engine.0.iter().filter_map(|job| match job {
            Job::SavePicture { picture, to, .. } => Some((picture, to)),
            _ => None,
        });
        let saved: Vec<_> = saved.collect();
        assert_eq!(saved, [(&Box::new(position), &to)]);
        // Nothing is kept for a question that nobody was asked.
        let jobs = engine.0.len();
        second.answer(&mut desk, Some(folder.path().join("velocity.svg")));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(
            !engine.0[jobs..]
                .iter()
                .any(|job| matches!(job, Job::SavePicture { .. }))
        );
    }

    #[test]
    fn a_question_for_the_work_waits_for_another_dialog() {
        let mut desk = Desk::default();
        let mut dialogs = Dialogs::new();
        let table = Request::AskWhereToPutTable(&FORMATS[0]);
        dialogs.open = Some(Question::new(table, &desk));
        for request in [
            Request::AskWhatToOpen,
            Request::AskWhereToSave,
            Request::Quit,
        ] {
            desk.request(request);
        }
        let now: Vec<_> = dialogs.next(&mut desk).iter().map(|q| q.request).collect();
        assert_eq!(now, [Request::AskWhatToOpen, Request::Quit]);
        assert!(dialogs.next(&mut desk).is_empty());
        dialogs.open = None;
        let now = dialogs.next(&mut desk);
        assert_eq!(now.len(), 1);
        assert_eq!(now[0].request, Request::AskWhereToSave);
        // The dialog for it is open already.
        dialogs.open = Some(now[0]);
        desk.request(Request::AskWhereToSave);
        dialogs.next(&mut desk);
        assert!(desk.take_requests().is_empty());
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
