//! The whole window: an open clip or none, and the questions around it.

mod leaving;
mod saving;
#[cfg(test)]
mod tests;

use super::session::Next;
use super::{
    Decision, Engine, Job, LeftBehind, News, NoVideo, Opened, Pictures, Report, Session,
    TableToSave, Version, Wanted, Work, is_project, name,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use tracker_core::export::{Format, Picture, PictureFormat};
use tracker_core::import::is_foreign;
use tracker_core::project::Project;
use tracker_core::video::Offer;

/// Something the user has to wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Opening,
    MakingSample,
}

/// What was asked for that would lose unsaved work.
#[derive(Clone, Debug, PartialEq)]
pub enum Leaving {
    Open(PathBuf),
    /// Several pictures.
    OpenSeveral(Vec<PathBuf>),
    /// Work that a crash left behind.
    Recover(u64),
    Sample,
    Quit,
}

/// Something only the surrounding program can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Let the user choose a video or project.
    AskWhatToOpen,
    /// Let the user choose a folder of numbered pictures.
    AskForFolder,
    /// Let the user find the video of a project.
    AskForVideo,
    /// Let the user choose the next clip of the same experiment.
    AskForAnother,
    /// Let the user choose a file with a table for the tool with this key.
    AskForTable(&'static str),
    AskWhereToSave,
    /// The same, for a copy beside the project's own file.
    AskWhereToSaveCopy,
    AskWhereToPutTable(&'static Format),
    /// For the picture that got this number when it was asked for.
    AskWhereToPutPicture(&'static PictureFormat, u64),
    /// For a table that a tool made, with its number. The word is what it is of, such as
    /// "spectrum", and goes into the name to begin with.
    AskWhereToPutToolTable(&'static Format, &'static str, u64),
    Quit,
}

impl Request {
    /// Whether it asks for a file to write what is open now.
    pub fn is_to_save(self) -> bool {
        match self {
            Self::AskWhereToSave
            | Self::AskWhereToSaveCopy
            | Self::AskWhereToPutTable(_)
            | Self::AskWhereToPutPicture(..)
            | Self::AskWhereToPutToolTable(..) => true,
            Self::AskWhatToOpen
            | Self::AskForFolder
            | Self::AskForVideo
            | Self::AskForAnother
            | Self::AskForTable(_)
            | Self::Quit => false,
        }
    }

    /// Whether it asks where the work goes, and not only a table or a picture.
    pub fn asks_for_work(self) -> bool {
        match self {
            Self::AskWhereToPutTable(_)
            | Self::AskWhereToPutPicture(..)
            | Self::AskWhereToPutToolTable(..) => false,
            _ => self.is_to_save(),
        }
    }
}

/// What waits for a video that the user has to find.
#[derive(Clone, Debug)]
enum Missing {
    Of(Box<NoVideo>),
    /// It is in a file of another program.
    OfForeign(Box<Wanted>),
}

/// A project that was handed over to be saved.
#[derive(Debug)]
struct Saving {
    version: Version,
    project: Box<Project>,
    /// Why it did not work, once that is known.
    failed: Option<String>,
}

/// Told once the clip is no longer open.
const TOO_LATE: &str = "Not saved: another clip has been opened since.";

/// Follows what went wrong with a file, once the clip is no longer open.
const LATER: &str = "The work is offered the next time the program starts.";

#[derive(Debug, Default)]
pub struct Desk {
    open: Option<Session>,
    busy: Option<Busy>,
    /// What went wrong last, until it is waved away.
    pub problem: Option<String>,
    /// What went well last, until the next thing happens.
    pub notice: Option<String>,
    /// A project whose video the user has to find. Kept until it is open, so that a
    /// wrong guess does not lose it.
    missing: Option<Missing>,
    /// Pictures that can be opened, until the user has chosen.
    pictures_offered: Option<Box<Offer>>,
    /// What became of the file of another program that the open clip is from.
    report: Option<Box<Report>>,
    leaving: Option<Leaving>,
    /// Do what was asked once the project has been saved.
    leave_after_saving: bool,
    /// Files handed over to be written that nothing has been heard of yet, first to
    /// last. A table or a picture has no version.
    writing: VecDeque<Option<Version>>,
    /// Graphs as they were when the user asked to save them, each with its number, until
    /// their files have names.
    pictures: Vec<(u64, Box<Picture>)>,
    /// The same for tables that tools made.
    tool_tables: Vec<(u64, Box<TableToSave>)>,
    /// How many of both have been asked for.
    asked_for: u64,
    /// The last save of the open clip, until it is done.
    last_save: Option<Saving>,
    /// Work whose name was refused, until it gets another or is given up. An older save
    /// may still be on its way.
    refused: Option<Saving>,
    /// Such saves of clips that are no longer open.
    unsure: Vec<Saving>,
    /// Whether copies are being kept, so that work that is not saved can be offered the
    /// next time.
    pub keeps_copies: bool,
    /// The user is choosing where to save the open clip.
    asks_where: bool,
    /// Where the project was not saved, as something else has saved there since.
    changed: Option<PathBuf>,
    /// What crashes left behind, until the user has decided.
    left_behind: Vec<LeftBehind>,
    decisions: Vec<Decision>,
    requests: Vec<Request>,
    /// What the next clip of the same experiment starts with. Only a clip that was
    /// chosen for it gets this.
    another: Option<Box<Next>>,
    jobs: Vec<Job>,
    /// Counts clips opened, to tell what belongs to the last one.
    opened: u64,
}

impl Desk {
    /// The open clip.
    pub fn session(&self) -> Option<&Session> {
        self.open.as_ref()
    }

    /// The open clip, to change it. Not while another is being opened, as that one
    /// takes its place and the change would be lost.
    pub fn session_mut(&mut self) -> Option<&mut Session> {
        self.open.as_mut().filter(|_| self.busy.is_none())
    }

    pub fn busy(&self) -> Option<Busy> {
        self.busy
    }

    pub fn opened(&self) -> u64 {
        self.opened
    }

    pub fn missing(&self) -> Option<&NoVideo> {
        match &self.missing {
            Some(Missing::Of(waiting)) => Some(waiting),
            _ => None,
        }
    }

    /// The same, if it is in a file of another program.
    pub fn wanted(&self) -> Option<&Wanted> {
        match &self.missing {
            Some(Missing::OfForeign(waiting)) => Some(waiting),
            _ => None,
        }
    }

    /// What became of the file of another program that the open clip is from.
    pub fn report(&self) -> Option<&Report> {
        self.report.as_deref()
    }

    /// Give up on a project whose video is missing, also if one is just being tried.
    pub fn forget_missing(&mut self) {
        self.missing = None;
        self.stop_opening();
    }

    /// Open the waiting project without the pictures that are gone.
    pub fn open_without_missing(&mut self) {
        if let Some(waiting) = self.missing().cloned() {
            self.problem = None;
            self.busy = Some(Busy::Opening);
            self.jobs.push(Job::AttachSome(Box::new(waiting)));
        }
    }

    /// Pictures that can be opened together, for the user to choose.
    pub fn pictures_offered(&self) -> Option<&Offer> {
        self.pictures_offered.as_deref()
    }

    /// Open these, which were offered. Unsaved work has been asked about by now.
    pub fn open_pictures(&mut self, files: Vec<PathBuf>) {
        self.pictures_offered = None;
        self.problem = None;
        self.busy = Some(Busy::Opening);
        self.jobs.push(Job::OpenPictures(files));
    }

    /// Open none of them.
    pub fn refuse_pictures(&mut self) {
        self.pictures_offered = None;
        self.another = None;
    }

    /// Work was left behind by a crash.
    pub fn offer(&mut self, left_behind: Vec<LeftBehind>) {
        self.left_behind = left_behind;
    }

    /// What to offer now. Nothing while something is being opened.
    pub fn offered(&self) -> &[LeftBehind] {
        let waits = self.busy.is_some()
            || self.missing.is_some()
            || self.pictures_offered.is_some()
            || self.changed.is_some()
            || self.leaving.is_some();
        if waits { &[] } else { &self.left_behind }
    }

    /// Open work left behind. It stays on offer until it is open.
    pub fn recover(&mut self, id: u64) {
        self.leave(Leaving::Recover(id));
    }

    pub fn discard(&mut self, id: u64) {
        self.left_behind.retain(|one| one.id != id);
        self.decisions.push(Decision::Discard(id));
    }

    /// Decide the next time the program starts.
    pub fn recover_later(&mut self) {
        self.left_behind.clear();
        self.decisions.push(Decision::Later);
    }

    pub fn take_decisions(&mut self) -> Vec<Decision> {
        std::mem::take(&mut self.decisions)
    }

    /// The project's file, if something else has changed it and the user has to say
    /// what to do.
    pub fn changed(&self) -> Option<&Path> {
        self.changed.as_deref()
    }

    pub fn request(&mut self, request: Request) {
        self.requests.push(request);
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// Whether the user is still to be asked where the work goes. A dialog that is open
    /// now asks something else then.
    pub(super) fn has_to_ask_where(&self) -> bool {
        self.requests.iter().any(|request| request.asks_for_work())
    }

    /// Open a file that was chosen or dropped.
    pub fn open_file(&mut self, path: PathBuf) {
        self.another = None;
        self.leave(Leaving::Open(path));
    }

    /// Open what was chosen or dropped together.
    pub fn open_files(&mut self, paths: Vec<PathBuf>) {
        match <[PathBuf; 1]>::try_from(paths) {
            Ok([path]) => self.open_file(path),
            Err(paths) if paths.is_empty() => {}
            Err(paths) => {
                self.another = None;
                self.leave(Leaving::OpenSeveral(paths));
            }
        }
    }

    /// Give up waiting for a file, for example on a drive that does not answer, and
    /// go back to the clip that is open.
    pub fn stop_opening(&mut self) {
        if self.busy.take().is_some() {
            self.jobs.push(Job::StopOpening);
        }
    }

    /// Open one as the next clip of the same experiment.
    pub fn open_another(&mut self, path: PathBuf) {
        self.open_others(vec![path]);
    }

    /// Open the video or the pictures chosen as the next clip of the same experiment.
    pub fn open_others(&mut self, mut paths: Vec<PathBuf>) {
        if paths
            .iter()
            .any(|path| is_project(path) || is_foreign(path))
        {
            self.problem = Some("That is a project. Choose the video of the next run.".into());
        } else if self.another.is_some() {
            // Or it would be taken for the video of that project.
            self.missing = None;
            self.leave(if paths.len() == 1 {
                Leaving::Open(paths.remove(0))
            } else {
                Leaving::OpenSeveral(paths)
            });
        } else {
            self.problem = Some(
                "Something else was opened meanwhile, so that video was not. Ask for the next run again.".into(),
            );
        }
    }

    /// Do work that somebody outside has for a tool of the open clip.
    pub fn work_for_tool(&mut self, work: Work) {
        self.with_session(|session| session.start_work(work));
    }

    pub fn open_sample(&mut self) {
        self.another = None;
        self.leave(Leaving::Sample);
    }

    fn find_video_of(&mut self, id: u64) {
        let one = self.left_behind.iter().find(|one| one.id == id);
        if let Some(Ok(project)) = one.map(|one| &one.work) {
            self.busy = Some(Busy::Opening);
            self.jobs.push(Job::Recover(Box::new(NoVideo {
                project: (**project).clone(),
                file: None,
                recovered: Some(id),
                why: None,
                some_at: None,
            })));
        }
    }

    /// Hand new jobs to the engine and take in its news.
    pub fn exchange(&mut self, engine: &mut dyn Engine, pictures: &mut Pictures) {
        // Jobs first, so that no news of a run just stopped gets through.
        self.hand_over(engine);
        while let Some(news) = engine.news() {
            match news {
                News::Picture(picture) => {
                    let shown = self.open.as_ref().map_or(0, Session::frame);
                    pictures.add(picture, shown);
                }
                News::Shown { request } => pictures.done(request),
                news @ (News::Opened(_) | News::Imported(..)) => {
                    // Any kept are of the clip before.
                    *pictures = Pictures::default();
                    self.hear(news);
                }
                news => self.hear(news),
            }
        }
        if let Some(session) = &mut self.open {
            session.caught_up();
        }
        self.hand_over(engine);
    }

    fn hand_over(&mut self, engine: &mut dyn Engine) {
        if let Some(session) = &mut self.open {
            self.jobs.extend(session.take_jobs());
            if let Some(next) = session.take_another() {
                self.another = Some(next);
                self.requests.push(Request::AskForAnother);
            }
            let table = session.take_wanted_table();
            self.requests.extend(table.map(Request::AskForTable));
        }
        let made = self.open.as_mut().and_then(Session::take_tool_table);
        if let Some((what, table)) = made {
            self.ask_where_to_put_table(what, table);
        }
        for job in self.jobs.drain(..) {
            engine.start(job);
        }
    }

    fn hear(&mut self, news: News) {
        let written = match news {
            News::Saved { .. }
            | News::ChangedElsewhere { .. }
            | News::TableSaved(_)
            | News::PictureSaved(_)
            // They are written one after another. The user may have given up on it.
            | News::Failed(_) => self.writing.pop_front().flatten(),
            _ => None,
        };
        match news {
            News::Opened(opened) => self.opened_now(*opened, None),
            News::Imported(opened, report) => self.opened_now(*opened, Some(report)),
            News::VideoMissing(waiting) => {
                self.busy = None;
                self.missing = Some(Missing::Of(waiting));
            }
            News::VideoWanted(waiting) => {
                self.busy = None;
                self.missing = Some(Missing::OfForeign(waiting));
            }
            News::Offered(offer) => {
                self.busy = None;
                self.missing = None;
                self.pictures_offered = Some(offer);
            }
            News::NotOpened(why) => {
                self.busy = None;
                self.problem = Some(why);
            }
            News::Failed(why) => {
                self.stay();
                self.problem = Some(self.failed(written, why));
            }
            News::Saved { to, version, video } => self.saved(to, version, video),
            News::ChangedElsewhere { to, version } => {
                let why = self.failed(Some(version), not_saved(&to));
                if version.clip == self.opened {
                    self.changed = Some(to);
                } else {
                    self.problem = Some(why);
                }
            }
            News::TableSaved(file) | News::PictureSaved(file) => {
                self.notice = Some(format!("Saved {}", name(&file)));
                // Not while the user still has to say where to save the rest.
                if !self.has_unsaved_work() {
                    self.go_on_leaving();
                }
            }
            News::FollowingFailed(why) => {
                self.problem = Some(why);
                self.with_session(Session::follow_ended);
            }
            News::Step(step) => {
                if step.found.is_ok_and(|mark| mark.is_click()) {
                    self.problem = None;
                }
                self.with_session(|s| s.follow_step(&step));
            }
            News::Looked { request, guess } => {
                self.with_session(|s| s.looked(request, guess));
                if self.session().is_some_and(Session::is_asking) {
                    // It would stand in the place of the question.
                    self.problem = None;
                }
            }
            News::WorkDone { tool, answer } => self.with_session(|s| s.work_done(tool, answer)),
            News::Painted {
                request,
                picture,
                has_gaps,
            } => {
                self.with_session(|s| s.painted(request, picture, has_gaps));
            }
            News::AllPainted { request } => self.with_session(|s| s.all_painted(request)),
            News::FollowingEnded => self.with_session(Session::follow_ended),
            News::Picture(_) | News::Shown { .. } => {}
        }
    }

    fn opened_now(&mut self, opened: Opened, report: Option<Box<Report>>) {
        // A project has settings of its own.
        let has_settings = opened.file.is_some() || opened.recovered.is_some() || report.is_some();
        self.busy = None;
        self.missing = None;
        self.pictures_offered = None;
        // An answer would now save the new clip over the project before it.
        if let Some(file) = self.changed.take() {
            self.stay();
            self.problem = Some(not_saved(&file));
        }
        // Nor is there anything left to ask about the clip before, unless it is
        // being saved right now.
        if !self.is_waiting_to_leave() {
            self.stay();
        }
        // The dialog would ask where to save the new clip instead.
        let asked = self.requests.len();
        self.requests.retain(|request| !request.is_to_save());
        if self.requests.len() < asked {
            self.stay();
            self.problem = Some(if self.asks_where && self.has_unsaved_work() {
                self.and_later(TOO_LATE)
            } else {
                TOO_LATE.into()
            });
        }
        self.let_go();
        self.let_go_unnamed();
        self.opened += 1;
        if let Some(id) = opened.recovered {
            self.left_behind.clear();
            self.decisions.push(Decision::Recovered(id));
        }
        self.open = Some(match self.another.take() {
            Some(next) if !has_settings => next.begin(opened),
            _ if report.is_some() => Session::unsaved(opened),
            _ => Session::new(opened),
        });
        self.report = report;
    }

    fn with_session(&mut self, act: impl FnOnce(&mut Session)) {
        if let Some(session) = &mut self.open {
            act(session);
        }
    }
}

fn not_saved(file: &Path) -> String {
    let name = name(file);
    format!("{name} was not saved, because something else has changed it since.")
}
