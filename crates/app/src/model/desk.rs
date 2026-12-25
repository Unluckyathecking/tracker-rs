//! The whole window: an open clip or none, and the questions around it.

use super::session::Next;
use super::{
    Decision, Engine, Job, LeftBehind, News, NoVideo, Pictures, Session, Version, is_project,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use tracker_core::project::Project;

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
    /// Let the user find the video of a project.
    AskForVideo,
    /// Let the user choose the next clip of the same experiment.
    AskForAnother,
    AskWhereToSave,
    /// The same, for a copy beside the project's own file.
    AskWhereToSaveCopy,
    AskWhereToPutTable,
    Quit,
}

impl Request {
    /// Whether it asks for a file to write what is open now.
    pub fn is_to_save(self) -> bool {
        match self {
            Self::AskWhereToSave | Self::AskWhereToSaveCopy | Self::AskWhereToPutTable => true,
            Self::AskWhatToOpen | Self::AskForVideo | Self::AskForAnother | Self::Quit => false,
        }
    }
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
    missing: Option<Box<NoVideo>>,
    leaving: Option<Leaving>,
    /// Do what was asked once the project has been saved.
    leave_after_saving: bool,
    /// Files handed over to be written that nothing has been heard of yet, first to
    /// last. A table has no version.
    writing: VecDeque<Option<Version>>,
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
        self.missing.as_deref()
    }

    /// Give up on a project whose video is missing.
    pub fn forget_missing(&mut self) {
        self.missing = None;
    }

    /// Work was left behind by a crash.
    pub fn offer(&mut self, left_behind: Vec<LeftBehind>) {
        self.left_behind = left_behind;
    }

    /// What to offer now. Nothing while something is being opened.
    pub fn offered(&self) -> &[LeftBehind] {
        let waits = self.busy.is_some()
            || self.missing.is_some()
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

    /// What is waiting for an answer about unsaved work.
    pub fn leaving(&self) -> Option<&Leaving> {
        self.leaving.as_ref()
    }

    /// What is lost by going on to another run without saving this one, if that is what
    /// waits. A clip with a file loses only what is new since then.
    pub fn leaves_behind(&self) -> Option<&'static str> {
        let is_open = matches!(self.leaving, Some(Leaving::Open(_)));
        let has_file = self.open.as_ref().is_some_and(|s| s.file.is_some());
        let next = self.another.as_ref().filter(|_| is_open && !has_file)?;
        Some(next.leaves_behind())
    }

    /// Whether that is only waiting for files to be written. Work that is in none of
    /// them is still asked about.
    pub fn is_waiting_to_leave(&self) -> bool {
        let is_written = !self.has_unsaved_work() || self.is_being_saved();
        self.leaving.is_some() && self.leave_after_saving && !self.writing.is_empty() && is_written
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

    /// Open a file that was chosen or dropped.
    pub fn open_file(&mut self, path: PathBuf) {
        self.another = None;
        self.leave(Leaving::Open(path));
    }

    /// Give up waiting for a file, for example on a drive that does not answer, and
    /// go back to the clip that is open.
    pub fn stop_opening(&mut self) {
        if self.busy.take().is_some() {
            self.jobs.push(Job::StopOpening);
        }
    }

    /// Open the video chosen as the next clip of the same experiment.
    pub fn open_another(&mut self, path: PathBuf) {
        if is_project(&path) {
            self.problem = Some("That is a project. Choose the video of the next run.".into());
        } else if self.another.is_some() {
            // Or it would be taken for the video of that project.
            self.missing = None;
            self.leave(Leaving::Open(path));
        } else {
            self.problem = Some(
                "Something else was opened meanwhile, so that video was not. Ask for the next run again.".into(),
            );
        }
    }

    pub fn open_sample(&mut self) {
        self.another = None;
        self.leave(Leaving::Sample);
    }

    pub fn quit(&mut self) {
        self.leave(Leaving::Quit);
    }

    /// Whether the window may close now.
    pub fn may_quit(&self) -> bool {
        !self.has_unsaved_work() && self.writing.is_empty()
    }

    /// The work that would be lost now, and which state of it this is.
    pub fn unsaved_work(&self) -> Option<(Version, &Project)> {
        let session = self.open.as_ref().filter(|s| s.is_unsaved())?;
        Some((session.version(self.opened), session.project()))
    }

    /// Whether work is on its way to a file, and not only a table.
    pub fn is_saving_work(&self) -> bool {
        let last = self.last_save.as_ref();
        !self.writing.is_empty() && last.is_some_and(|save| save.failed.is_none())
    }

    /// What was to be saved before its clip was left, and may not have been.
    pub fn unsure(&self) -> impl Iterator<Item = (Version, &Project)> {
        self.unsure
            .iter()
            .map(|save| (save.version, &*save.project))
    }

    fn has_unsaved_work(&self) -> bool {
        self.unsaved_work().is_some()
    }

    /// Whether the work is on its way to its file just as it is now.
    fn is_being_saved(&self) -> bool {
        let now = self.open.as_ref().map(|s| s.version(self.opened));
        let last = self.last_save.as_ref().filter(|save| save.failed.is_none());
        !self.writing.is_empty() && now.is_some() && now == last.map(|save| save.version)
    }

    fn leave(&mut self, to: Leaving) {
        let unsaved = self.has_unsaved_work();
        // Closing the window would cut off a table as well.
        let must_wait = to == Leaving::Quit && !self.writing.is_empty() && !unsaved;
        if must_wait || (unsaved && self.is_being_saved()) {
            self.leaving = Some(to);
            self.leave_after_saving = true;
        } else if unsaved {
            // The question shows what goes wrong from now on.
            self.problem = None;
            self.leaving = Some(to);
        } else {
            self.go(to);
        }
    }

    fn go(&mut self, to: Leaving) {
        // The user knows of these, and has decided.
        self.last_save.take_if(|save| save.failed.is_some());
        self.refused = None;
        self.problem = None;
        self.notice = None;
        // What is found from now on would be lost.
        self.with_session(|s| {
            s.stop();
            s.stop_all_work();
        });
        match to {
            Leaving::Open(path) => {
                self.busy = Some(Busy::Opening);
                self.jobs.push(match &self.missing {
                    Some(waiting) if !is_project(&path) => Job::Attach {
                        waiting: waiting.clone(),
                        video: path,
                    },
                    _ => Job::Open(path),
                });
            }
            Leaving::Recover(id) => self.find_video_of(id),
            Leaving::Sample => {
                self.busy = Some(Busy::MakingSample);
                self.jobs.push(Job::Sample);
            }
            Leaving::Quit => self.requests.push(Request::Quit),
        }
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
            })));
        }
    }

    pub fn save_and_leave(&mut self) {
        // Or more would be found after what is saved.
        self.with_session(Session::stop);
        self.problem = None;
        self.leave_after_saving = true;
        self.save_now();
    }

    /// Do not wait for files either.
    pub fn leave_without_saving(&mut self) {
        self.leave_after_saving = false;
        self.asks_where = false;
        if let Some(to) = self.leaving.take() {
            if to == Leaving::Quit {
                self.unsure
                    .extend(self.last_save.take_if(|save| save.failed.is_none()));
                self.open = None;
                self.writing.clear();
            }
            self.go(to);
        }
    }

    pub fn stay(&mut self) {
        self.leaving = None;
        self.leave_after_saving = false;
        self.changed = None;
    }

    /// Save where it was saved before, or ask where. Not while another clip is being
    /// opened, as answers about this one would come too late.
    pub fn save(&mut self) {
        if self.busy.is_none() {
            self.save_now();
        }
    }

    fn save_now(&mut self) {
        match self.open.as_ref().map(|s| s.file.clone()) {
            Some(Some(file)) => self.start_saving(file, false),
            Some(None) => self.ask_where(Request::AskWhereToSave),
            None => {}
        }
    }

    /// Save where the user chose, and has agreed to replace what is there.
    pub fn save_to(&mut self, to: PathBuf) {
        self.start_saving(to, true);
    }

    /// Keep what something else saved, and save this beside it.
    pub fn save_copy(&mut self) {
        if self.changed.take().is_some() {
            self.ask_where(Request::AskWhereToSaveCopy);
        }
    }

    fn ask_where(&mut self, request: Request) {
        self.asks_where = true;
        self.request(request);
    }

    pub fn replace_changed(&mut self) {
        if let Some(to) = self.changed.take() {
            self.start_saving(to, true);
        }
    }

    fn start_saving(&mut self, to: PathBuf, replace: bool) {
        self.asks_where = false;
        self.refused = None;
        if let Some(session) = &self.open {
            let version = session.version(self.opened);
            let project = Box::new(session.project().clone());
            self.jobs.push(Job::Save {
                project: project.clone(),
                to,
                version,
                replace,
            });
            self.last_save = Some(Saving {
                version,
                project,
                failed: None,
            });
            self.writing.push_back(Some(version));
        }
    }

    pub fn save_table_to(&mut self, to: PathBuf) {
        if let Some(session) = &self.open {
            let text = session.table_text();
            self.jobs.push(Job::SaveTable { text, to });
            self.writing.push_back(None);
        }
    }

    /// Nothing was written, and this is why. A question about unsaved work stays open.
    pub fn refuse_to_save(&mut self, why: String) {
        if std::mem::take(&mut self.asks_where) && !self.is_being_saved() {
            // The next clip may open before the user has chosen another name.
            self.refused = self.save_of_now(Some(TOO_LATE.into()));
        }
        self.leave_after_saving = false;
        self.problem = Some(why);
    }

    /// A name was chosen for this clip, and another one is open now.
    pub fn refuse_name_for(&mut self, clip: u64) {
        let why = "Not saved: the name was chosen for the clip that was open before.";
        let is_kept = self.unsure.iter().any(|save| save.version.clip == clip);
        let why = if is_kept {
            self.and_later(why)
        } else {
            why.into()
        };
        self.refuse_to_save(why);
    }

    /// The user closed a file dialog without choosing.
    pub fn nothing_chosen(&mut self) {
        self.asks_where = false;
        self.stay();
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
                News::Opened(opened) => {
                    // Any kept are of the clip before.
                    *pictures = Pictures::default();
                    self.hear(News::Opened(opened));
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
            // They are written one after another. The user may have given up on it.
            | News::Failed(_) => self.writing.pop_front().flatten(),
            _ => None,
        };
        match news {
            News::Opened(opened) => {
                self.busy = None;
                self.missing = None;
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
                    // A project has settings of its own.
                    Some(next) if opened.file.is_none() && opened.recovered.is_none() => {
                        next.begin(*opened)
                    }
                    _ => Session::new(*opened),
                });
            }
            News::VideoMissing(waiting) => {
                self.busy = None;
                self.missing = Some(waiting);
            }
            News::NotOpened(why) => {
                self.busy = None;
                self.problem = Some(why);
            }
            News::Failed(why) => {
                self.stay();
                self.problem = Some(self.failed(written, why));
            }
            News::Saved { to, version } => self.saved(to, version),
            News::ChangedElsewhere { to, version } => {
                let why = self.failed(Some(version), not_saved(&to));
                if version.clip == self.opened {
                    self.changed = Some(to);
                } else {
                    self.problem = Some(why);
                }
            }
            News::TableSaved(file) => {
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
            News::FollowingEnded => self.with_session(Session::follow_ended),
            News::Picture(_) | News::Shown { .. } => {}
        }
    }

    /// The open clip goes, and perhaps before its last save is done.
    fn let_go(&mut self) {
        let saves = [self.last_save.take(), self.refused.take()];
        for save in saves.into_iter().flatten() {
            if let Some(why) = &save.failed {
                self.problem = Some(self.and_later(why));
            }
            self.unsure.push(save);
        }
    }

    /// The open clip goes before the user has said where to save it. Whatever was
    /// answered before that, the last answer was to save.
    fn let_go_unnamed(&mut self) {
        if std::mem::take(&mut self.asks_where) {
            self.unsure.extend(self.save_of_now(None));
        }
    }

    /// A save of the unsaved work, although it is on its way to no file.
    fn save_of_now(&self, failed: Option<String>) -> Option<Saving> {
        let (version, project) = self.unsaved_work()?;
        Some(Saving {
            version,
            project: Box::new(project.clone()),
            failed,
        })
    }

    /// A save did not work. Gives what to tell the user.
    fn failed(&mut self, version: Option<Version>, why: String) -> String {
        if let Some(save) = &mut self.last_save
            && Some(save.version) == version
        {
            save.failed = Some(why.clone());
        }
        if self.unsure.iter().any(|save| Some(save.version) == version) {
            return self.and_later(&why);
        }
        why
    }

    fn and_later(&self, why: &str) -> String {
        if self.keeps_copies {
            format!("{why} {LATER}")
        } else {
            why.to_owned()
        }
    }

    fn with_session(&mut self, act: impl FnOnce(&mut Session)) {
        if let Some(session) = &mut self.open {
            act(session);
        }
    }

    fn saved(&mut self, file: PathBuf, version: Version) {
        self.notice = Some(format!("Saved {}", name(&file)));
        self.last_save.take_if(|save| save.version == version);
        self.unsure.retain(|save| save.version != version);
        // Another clip may have been opened since.
        if version.clip == self.opened {
            self.with_session(|s| s.was_saved(file, version));
        }
        self.go_on_leaving();
    }

    fn go_on_leaving(&mut self) {
        // Saving may have been for another reason, but it answers the question too.
        let is_answered = !self.has_unsaved_work();
        if (std::mem::take(&mut self.leave_after_saving) || is_answered)
            && let Some(to) = self.leaving.take()
        {
            // Asks again if something was changed meanwhile.
            self.leave(to);
        }
    }
}

fn not_saved(file: &Path) -> String {
    let name = name(file);
    format!("{name} was not saved, because something else has changed it since.")
}

fn name(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{circle, opened, place, step, tracked};
    use crate::model::{Aim, Opened, Picture, Tool};
    use std::collections::VecDeque;
    use tracker_core::geom::Point;
    use tracker_core::image::Yuv;

    /// Remembers its jobs and tells the news it is given.
    #[derive(Default)]
    struct Fake {
        jobs: Vec<Job>,
        news: VecDeque<News>,
    }

    impl Engine for Fake {
        fn start(&mut self, job: Job) {
            self.jobs.push(job);
        }

        fn news(&mut self) -> Option<News> {
            self.news.pop_front()
        }
    }

    fn desk_with_clip() -> (Desk, Fake) {
        let (mut desk, mut engine) = (Desk::default(), Fake::default());
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        (desk, engine)
    }

    fn change(desk: &mut Desk) {
        let session = desk.session_mut().unwrap();
        session.move_zero(Point::new(5.0, 5.0));
        session.settle();
    }

    #[test]
    fn unsaved_work_is_asked_about_before_it_is_lost() {
        let (mut desk, mut engine) = desk_with_clip();
        assert!(desk.may_quit());
        change(&mut desk);
        assert!(!desk.may_quit());
        desk.open_file("other.mp4".into());
        assert_eq!(desk.leaving(), Some(&Leaving::Open("other.mp4".into())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(engine.jobs.is_empty());
        desk.leave_without_saving();
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(engine.jobs, [Job::Open("other.mp4".into())]);
    }

    /// Tell that the last save asked for has been done.
    fn save_done(engine: &mut Fake) {
        let saves = engine.jobs.iter().rev().find_map(|job| match job {
            Job::Save { to, version, .. } => Some((to.clone(), *version)),
            _ => None,
        });
        let (to, version) = saves.unwrap();
        engine.news.push_back(News::Saved { to, version });
    }

    #[test]
    fn saving_first_then_leaves() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.quit();
        desk.save_and_leave();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        desk.save_to("mine.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.may_quit());
        assert_eq!(desk.take_requests(), [Request::Quit]);
    }

    #[test]
    fn a_change_made_while_saving_is_still_unsaved() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.quit();
        desk.save_and_leave();
        desk.save_to("mine.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.session_mut().unwrap().set_window(15);
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(!desk.may_quit());
        assert_eq!(desk.leaving(), Some(&Leaving::Quit));
    }

    #[test]
    fn a_failed_save_leaves_the_work_unsaved() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        engine
            .news
            .push_back(News::Failed("The disk is full.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(!desk.may_quit() && desk.problem.is_some());
    }

    #[test]
    fn a_late_save_does_not_touch_the_clip_opened_since() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("first.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        engine.news.push_back(News::Opened(Box::new(opened())));
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        // Saving the second would otherwise write over the first.
        assert_eq!(desk.session().unwrap().file, None);
    }

    #[test]
    fn closing_waits_for_a_table_still_being_written() {
        let (mut desk, mut engine) = desk_with_clip();
        desk.save_table_to("a.csv".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(!desk.may_quit());
        desk.quit();
        assert!(desk.is_waiting_to_leave() && desk.take_requests().is_empty());
        engine.news.push_back(News::TableSaved("a.csv".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.may_quit() && desk.leaving().is_none());
        assert_eq!(desk.take_requests(), [Request::Quit]);
    }

    #[test]
    fn leaving_right_after_saving_waits_and_does_not_ask() {
        for to in [Leaving::Quit, Leaving::Sample] {
            let (mut desk, mut engine) = desk_with_clip();
            change(&mut desk);
            desk.save_to("mine.motion".into());
            desk.leave(to.clone());
            assert!(desk.is_waiting_to_leave());
            desk.exchange(&mut engine, &mut Pictures::default());
            save_done(&mut engine);
            desk.exchange(&mut engine, &mut Pictures::default());
            assert!(desk.leaving().is_none(), "{to:?}");
            let left = match to {
                Leaving::Quit => desk.take_requests() == [Request::Quit],
                _ => engine.jobs.last() == Some(&Job::Sample),
            };
            assert!(left, "{to:?}");
        }
    }

    #[test]
    fn a_file_that_fails_keeps_the_window_open() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        desk.quit();
        engine
            .news
            .push_back(News::Failed("The disk is full.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.leaving().is_none() && desk.take_requests().is_empty());
        assert!(!desk.may_quit() && desk.problem.is_some());
    }

    #[test]
    fn the_user_may_close_without_waiting() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("on a dead drive.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.quit();
        desk.leave_without_saving();
        assert!(desk.may_quit());
        assert_eq!(desk.take_requests(), [Request::Quit]);
        assert_eq!(desk.unsure().count(), 1, "nobody knows yet");
    }

    /// Something else has saved to the project's file. Then it is saved here, to close
    /// the window.
    fn desk_with_changed_file() -> (Desk, Fake) {
        let (mut desk, mut engine) = desk_with_saved_file();
        desk.quit();
        desk.save_and_leave();
        find_changed(&mut desk, &mut engine);
        (desk, engine)
    }

    /// Changed since.
    fn desk_with_saved_file() -> (Desk, Fake) {
        let (mut desk, mut engine) = desk_with_clip();
        desk.save_to("mine.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        change(&mut desk);
        (desk, engine)
    }

    /// The save asked for finds that something else has saved there.
    fn find_changed(desk: &mut Desk, engine: &mut Fake) {
        desk.exchange(engine, &mut Pictures::default());
        let Some(Job::Save { to, version, .. }) = engine.jobs.last().cloned() else {
            panic!("{:?}", engine.jobs);
        };
        engine
            .news
            .push_back(News::ChangedElsewhere { to, version });
        desk.exchange(engine, &mut Pictures::default());
    }

    #[test]
    fn closing_goes_on_once_there_is_nothing_left_to_save() {
        let (mut desk, mut engine) = desk_with_saved_file();
        desk.save();
        find_changed(&mut desk, &mut engine);
        // While the user is asked which version to keep.
        desk.quit();
        assert_eq!(desk.leaving(), Some(&Leaving::Quit));
        desk.replace_changed();
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.take_requests().is_empty());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.leaving().is_none() && desk.may_quit());
        assert_eq!(desk.take_requests(), [Request::Quit]);
    }

    /// Where the last save asked for goes, and whether it may replace what is there.
    fn last_save(engine: &Fake) -> (&Path, bool) {
        match engine.jobs.last() {
            Some(Job::Save { to, replace, .. }) => (to, *replace),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_file_changed_elsewhere_is_only_replaced_if_the_user_says_so() {
        let mine = Path::new("mine.motion");
        let (mut desk, mut engine) = desk_with_changed_file();
        assert_eq!(last_save(&engine), (mine, false));
        assert_eq!(desk.changed(), Some(mine));
        assert!(!desk.may_quit() && desk.take_requests().is_empty());
        desk.replace_changed();
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(last_save(&engine), (mine, true));
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        // The window was to close after that.
        assert!(desk.may_quit() && desk.changed().is_none());
        assert_eq!(desk.take_requests(), [Request::Quit]);
    }

    /// The dialog opens a moment after it is asked for, and then saves what is open.
    #[test]
    fn a_name_asked_for_one_clip_is_not_for_the_next() {
        let (mut desk, mut engine) = desk_with_clip();
        for request in [
            Request::AskWhereToSave,
            Request::AskWhereToSaveCopy,
            Request::AskWhereToPutTable,
        ] {
            desk.request(Request::AskWhatToOpen);
            desk.request(request);
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.take_requests(), [Request::AskWhatToOpen]);
            let why = desk.problem.take().expect("it is said");
            assert!(why.starts_with("Not saved"), "{why}");
        }
    }

    #[test]
    fn a_question_about_one_clip_is_not_asked_of_the_next() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.open_file("other.mp4".into());
        desk.leave_without_saving();
        // Closing the window while the other clip is on its way, and saving after all.
        desk.quit();
        assert_eq!(desk.leaving(), Some(&Leaving::Quit));
        desk.save_and_leave();
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.leaving(), None, "the new clip has no unsaved work");
        assert!(desk.take_requests().is_empty());
        let why = desk.problem.as_deref().expect("it is said");
        assert!(why.starts_with("Not saved"), "{why}");
        // Nor does saving something later close the window.
        change(&mut desk);
        desk.save_to("new.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.take_requests().is_empty());
    }

    /// The last answer was to save, whether or not the dialog is open yet.
    #[test]
    fn work_that_got_no_name_in_time_is_kept() {
        for (is_open, keeps_copies) in [(false, true), (true, true), (false, false)] {
            let (mut desk, mut engine) = desk_with_clip();
            desk.keeps_copies = keeps_copies;
            change(&mut desk);
            let (version, project) = desk.unsaved_work().unwrap();
            let project = project.clone();
            desk.open_file("other.mp4".into());
            desk.leave_without_saving();
            desk.quit();
            desk.save_and_leave();
            if is_open {
                assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
            }
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            let unsure: Vec<_> = desk.unsure().collect();
            assert_eq!(unsure, [(version, &project)]);
            if is_open {
                desk.refuse_name_for(version.clip);
            }
            let why = desk.problem.take().expect("it is said");
            assert!(why.starts_with("Not saved"), "{why}");
            assert_eq!(why.ends_with(LATER), keeps_copies, "{why}");
        }
    }

    /// The next run of the experiment, chosen while this one is open.
    fn choose_another(desk: &mut Desk, engine: &mut Fake) {
        let session = desk.session_mut().unwrap();
        session.ask_for_another("lamp", &vec![1, 2]).unwrap();
        desk.exchange(engine, &mut Pictures::default());
        assert_eq!(desk.take_requests(), [Request::AskForAnother]);
        desk.open_another("second.mp4".into());
    }

    #[test]
    fn a_run_that_got_no_name_in_time_is_kept() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        let (version, project) = desk.unsaved_work().unwrap();
        let project = project.clone();
        choose_another(&mut desk, &mut engine);
        desk.leave_without_saving();
        desk.quit();
        desk.save_and_leave();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        let unsure: Vec<_> = desk.unsure().collect();
        assert_eq!(unsure, [(version, &project)]);
        // The next one still starts with what came along.
        let next = desk.session().unwrap();
        assert_eq!(next.part::<Vec<i32>>("lamp").unwrap(), [1, 2]);
    }

    /// Such as one that is taken.
    #[test]
    fn work_whose_name_was_refused_is_kept_if_the_next_clip_opens() {
        for gives_up in [false, true] {
            let (mut desk, mut engine) = desk_with_clip();
            desk.keeps_copies = true;
            change(&mut desk);
            desk.open_file("other.mp4".into());
            desk.leave_without_saving();
            desk.quit();
            desk.save_and_leave();
            assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
            desk.refuse_to_save("Not saved: there is already such a file.".into());
            assert_eq!(desk.leaving(), Some(&Leaving::Quit));
            if gives_up {
                desk.stay();
                desk.open_file("third.mp4".into());
                desk.leave_without_saving();
            }
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.unsure().count(), usize::from(!gives_up));
            let told = desk.problem.take();
            let kept = format!("{TOO_LATE} {LATER}");
            assert_eq!(told, (!gives_up).then_some(kept));
        }
    }

    /// The work has changed since the save, which may end before the next clip opens.
    #[test]
    fn a_refused_name_loses_neither_the_work_nor_the_save_before() {
        for is_done in [false, true] {
            let (mut desk, mut engine, version, saved) = desk_left_during_a_save();
            let (newer, project) = desk.unsaved_work().unwrap();
            let project = project.clone();
            desk.quit();
            desk.save_and_leave();
            assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
            desk.refuse_to_save("Not saved: there is already such a file.".into());
            if is_done {
                save_done(&mut engine);
            }
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            let unsure: Vec<_> = desk.unsure().collect();
            let both = [(version, &saved), (newer, &project)];
            assert_eq!(unsure, both[usize::from(is_done)..]);
            assert_eq!(desk.problem, Some(format!("{TOO_LATE} {LATER}")));
        }
    }

    #[test]
    fn a_table_being_written_does_not_stand_for_the_work() {
        for to in [Leaving::Quit, Leaving::Sample] {
            let (mut desk, mut engine) = desk_with_clip();
            change(&mut desk);
            desk.save_table_to("a.csv".into());
            desk.leave(to.clone());
            desk.save_and_leave();
            // The work has no name yet, so not to wait would lose it.
            assert!(!desk.is_waiting_to_leave());
            assert_eq!(desk.leaving(), Some(&to));
            desk.save_to("mine.motion".into());
            assert!(desk.is_waiting_to_leave());
            desk.leave_without_saving();
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.unsure().count(), 1, "{to:?}");
        }
    }

    #[test]
    fn an_older_save_does_not_stand_for_the_work() {
        let (mut desk, _) = desk_with_clip();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        desk.quit();
        assert!(desk.is_waiting_to_leave());
        // As following does, which goes on meanwhile.
        desk.session_mut().unwrap().set_window(15);
        assert!(!desk.is_waiting_to_leave());
        desk.save_and_leave();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        assert!(!desk.is_waiting_to_leave());
        assert_eq!(desk.leaving(), Some(&Leaving::Quit));
    }

    #[test]
    fn a_table_does_not_keep_a_question_about_the_clip_before() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_table_to("a.csv".into());
        desk.open_file("other.mp4".into());
        desk.leave_without_saving();
        desk.quit();
        desk.save_and_leave();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.leaving(), None);
        assert_eq!(desk.unsure().count(), 1);
        engine.news.push_back(News::TableSaved("a.csv".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.take_requests().is_empty());
    }

    /// The next run and recovered work are unsaved from the start.
    #[test]
    fn a_save_of_the_clip_before_does_not_stand_for_the_next() {
        for recovered in [None, Some(4)] {
            let (mut desk, mut engine) = desk_with_clip();
            change(&mut desk);
            desk.save_to("mine.motion".into());
            choose_another(&mut desk, &mut engine);
            desk.leave_without_saving();
            desk.quit();
            assert!(desk.is_waiting_to_leave());
            let next = Opened {
                recovered,
                ..opened()
            };
            engine.news.push_back(News::Opened(Box::new(next)));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert!(!desk.is_waiting_to_leave(), "{recovered:?}");
            assert_eq!(desk.leaving(), Some(&Leaving::Quit));
            save_done(&mut engine);
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.leaving(), Some(&Leaving::Quit));
            assert!(!desk.may_quit() && desk.take_requests().is_empty());
        }
    }

    #[test]
    fn work_that_the_user_gave_up_is_not_kept() {
        // Some systems leave the window in use while the dialog for a file is open.
        for is_still_asked in [false, true] {
            let (mut desk, mut engine) = desk_with_clip();
            desk.keeps_copies = true;
            change(&mut desk);
            desk.open_file("other.mp4".into());
            desk.save_and_leave();
            if !is_still_asked {
                desk.nothing_chosen();
                desk.open_file("other.mp4".into());
            }
            desk.leave_without_saving();
            // A table is not the work.
            desk.request(Request::AskWhereToPutTable);
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.unsure().count(), 0);
            let why = desk.problem.as_deref();
            assert_eq!(why, Some("Not saved: another clip has been opened since."));
        }
    }

    /// Before the question is answered, or while the dialog for a file is open.
    #[test]
    fn a_question_still_open_goes_with_its_clip() {
        for has_answered in [false, true] {
            let (mut desk, mut engine) = desk_with_clip();
            change(&mut desk);
            desk.open_file("other.mp4".into());
            desk.leave_without_saving();
            desk.quit();
            if has_answered {
                desk.save_and_leave();
                assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
            }
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.leaving(), None, "answered: {has_answered}");
            assert!(desk.take_requests().is_empty());
        }
    }

    #[test]
    fn closing_goes_on_if_another_clip_comes_while_the_last_is_saved() {
        let (mut desk, mut engine) = desk_with_saved_file();
        desk.open_file("other.mp4".into());
        desk.leave_without_saving();
        desk.quit();
        desk.save_and_leave();
        desk.exchange(&mut engine, &mut Pictures::default());
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.is_waiting_to_leave());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.take_requests(), [Request::Quit]);
    }

    #[test]
    fn a_copy_leaves_a_file_changed_elsewhere_alone() {
        let (mut desk, mut engine) = desk_with_changed_file();
        desk.save_copy();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSaveCopy]);
        desk.save_to("copy.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(last_save(&engine).0, Path::new("copy.motion"));
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(
            desk.session().unwrap().file,
            Some("copy.motion".into()),
            "it goes on in the copy"
        );
        assert_eq!(desk.take_requests(), [Request::Quit]);

        // Without an answer nothing is saved and nothing is closed.
        let (mut desk, _) = desk_with_changed_file();
        desk.stay();
        assert!(desk.changed().is_none() && desk.leaving().is_none());
        assert!(!desk.may_quit() && desk.take_requests().is_empty());
    }

    /// Leave the clip while its first change is being saved. The second is not wanted.
    fn desk_left_during_a_save() -> (Desk, Fake, Version, Project) {
        let (mut desk, mut engine) = desk_with_clip();
        desk.keeps_copies = true;
        change(&mut desk);
        desk.save_to("mine.motion".into());
        let (version, project) = desk.unsaved_work().unwrap();
        let (version, project) = (version, project.clone());
        desk.session_mut().unwrap().set_window(15);
        desk.open_file("other.mp4".into());
        assert!(!desk.is_waiting_to_leave());
        desk.leave_without_saving();
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.unsure().count(), 0, "the clip is still open");
        (desk, engine, version, project)
    }

    #[test]
    fn a_save_that_nobody_waits_for_is_remembered_until_it_is_done() {
        let done: fn(Version) -> News = |version| News::Saved {
            to: "mine.motion".into(),
            version,
        };
        let changed: fn(Version) -> News = |version| News::ChangedElsewhere {
            to: "mine.motion".into(),
            version,
        };
        let failed: fn(Version) -> News = |_| News::Failed("The disk is full.".into());
        for (news, works) in [(done, true), (changed, false), (failed, false)] {
            // It may end after the next clip has opened, or before.
            for is_late in [true, false] {
                let (mut desk, mut engine, version, project) = desk_left_during_a_save();
                let next = News::Opened(Box::new(opened()));
                if is_late {
                    engine.news.push_back(next.clone());
                    desk.exchange(&mut engine, &mut Pictures::default());
                    let unsure: Vec<_> = desk.unsure().collect();
                    assert_eq!(unsure, [(version, &project)]);
                    assert_eq!(desk.problem, None);
                }
                engine.news.push_back(news(version));
                if !is_late {
                    engine.news.push_back(next);
                }
                desk.exchange(&mut engine, &mut Pictures::default());
                assert_eq!(desk.unsure().count(), usize::from(!works));
                let told = desk.problem.as_ref();
                assert_eq!(told.is_some_and(|why| why.ends_with(LATER)), !works);
                assert!(desk.may_quit() && desk.changed().is_none());
            }
        }
    }

    #[test]
    fn nothing_is_promised_if_no_copies_are_kept() {
        for is_late in [true, false] {
            let (mut desk, mut engine, ..) = desk_left_during_a_save();
            desk.keeps_copies = false;
            let failed = News::Failed("The disk is full.".into());
            let next = News::Opened(Box::new(opened()));
            let news = if is_late {
                [next, failed]
            } else {
                [failed, next]
            };
            engine.news.extend(news);
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.problem.as_deref(), Some("The disk is full."));
        }
    }

    #[test]
    fn a_table_is_not_work_that_can_be_offered_again() {
        let (mut desk, _) = desk_with_clip();
        desk.save_table_to("a.csv".into());
        desk.quit();
        assert!(desk.is_waiting_to_leave() && !desk.is_saving_work());
        desk.stay();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        desk.quit();
        assert!(desk.is_waiting_to_leave() && desk.is_saving_work());
    }

    /// A table is no reason to say that work was not saved.
    #[test]
    fn a_table_that_fails_says_nothing_of_the_clip_before() {
        let (mut desk, mut engine, version, _) = desk_left_during_a_save();
        engine.news.push_back(News::Opened(Box::new(opened())));
        engine.news.push_back(News::Saved {
            to: "mine.motion".into(),
            version,
        });
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.save_table_to("a.csv".into());
        engine
            .news
            .push_back(News::Failed("The disk is full.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.problem.as_deref(), Some("The disk is full."));
    }

    #[test]
    fn what_the_user_knows_was_not_saved_goes_if_the_user_says_so() {
        for to in [Leaving::Quit, Leaving::Sample] {
            let (mut desk, mut engine) = desk_with_clip();
            change(&mut desk);
            desk.save_to("mine.motion".into());
            engine
                .news
                .push_back(News::Failed("The disk is full.".into()));
            desk.exchange(&mut engine, &mut Pictures::default());
            desk.leave(to);
            assert!(!desk.is_waiting_to_leave());
            desk.leave_without_saving();
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.unsure().count(), 0);
        }
    }

    /// The next clip would otherwise be saved over the project of the one before.
    #[test]
    fn a_question_about_one_project_never_saves_the_next() {
        let answers: [fn(&mut Desk); 2] = [Desk::replace_changed, Desk::save_copy];
        for answer in answers {
            let (mut desk, mut engine) = desk_with_changed_file();
            let before = engine.jobs.len();
            engine.news.push_back(News::Opened(Box::new(opened())));
            desk.exchange(&mut engine, &mut Pictures::default());
            assert!(desk.changed().is_none() && desk.leaving().is_none());
            let told = desk.problem.clone().unwrap();
            assert!(told.starts_with("mine.motion was not saved"), "{told}");
            answer(&mut desk);
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(engine.jobs.len(), before, "{:?}", engine.jobs.last());
            assert!(desk.take_requests().is_empty());
        }
    }

    #[test]
    fn a_clip_about_to_go_is_not_saved_by_a_key() {
        let (mut desk, mut engine) = desk_with_clip();
        desk.save_to("mine.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.open_file("other.mp4".into());
        desk.save();
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(engine.jobs.last(), Some(&Job::Open("other.mp4".into())));
        // Unless the user is asked about unsaved work and says so.
        desk.quit();
        desk.save_and_leave();
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(last_save(&engine), (Path::new("mine.motion"), false));
    }

    fn waiting(why: Option<&str>) -> Box<NoVideo> {
        Box::new(NoVideo {
            project: opened().project,
            file: Some("throw.motion".into()),
            recovered: None,
            why: why.map(Into::into),
        })
    }

    #[test]
    fn a_missing_video_can_be_found_by_hand_after_wrong_guesses() {
        let (mut desk, mut engine) = (Desk::default(), Fake::default());
        engine.news.push_back(News::VideoMissing(waiting(None)));
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.open_file("another.mp4".into());
        // Not the right one.
        let told = waiting(Some("This is not the video."));
        engine.news.push_back(News::VideoMissing(told.clone()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.missing(), Some(&*told));
        // Not a video at all.
        desk.open_file("notes.txt".into());
        engine
            .news
            .push_back(News::NotOpened("This is not a video.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.missing().is_some() && desk.problem.is_some());
        desk.open_file("moved.mp4".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        let right = Job::Attach {
            waiting: told,
            video: "moved.mp4".into(),
        };
        assert_eq!(engine.jobs.last(), Some(&right));
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.missing().is_none() && desk.problem.is_none());
    }

    #[test]
    fn a_failed_start_leaves_the_project_as_it_was() {
        let (mut desk, mut engine) = desk_with_clip();
        let session = desk.session_mut().unwrap();
        session.skip_length();
        session.track(0, circle(Point::new(9.0, 9.0)));
        engine
            .news
            .push_back(News::FollowingFailed("Nothing there.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.problem.as_deref(), Some("Nothing there."));
        let session = desk.session().unwrap();
        assert!(session.is_settled() && session.can_undo().is_none());
    }

    #[test]
    fn a_problem_goes_away_once_tracking_works() {
        let (mut desk, mut engine) = desk_with_clip();
        desk.problem = Some("Nothing there.".into());
        let session = desk.session_mut().unwrap();
        session.skip_length();
        session.track(0, circle(Point::new(9.0, 9.0)));
        let found = step(0, Ok(tracked(0, 0, 0)));
        engine.news.push_back(News::Step(found));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.problem, None);
    }

    #[test]
    fn marking_by_hand_still_works_when_nothing_can_be_followed() {
        let (mut desk, mut engine) = desk_with_clip();
        let session = desk.session_mut().unwrap();
        session.skip_length();
        session.track(0, circle(place(0)));
        engine
            .news
            .push_back(News::FollowingFailed("Nothing there.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        let session = desk.session_mut().unwrap();
        session.use_tool(Some(Tool::Mark));
        assert_eq!(session.aim(), Aim::Object(Tool::Mark));
        session.click(0, place(0));
        session.click(2, place(2));
        assert_eq!(session.object().marks.len(), 2);
    }

    #[test]
    fn nothing_can_be_changed_while_a_file_opens() {
        let (mut desk, mut engine) = desk_with_clip();
        desk.open_file("other.mp4".into());
        assert!(desk.session_mut().is_none() && desk.session().is_some());
        desk.exchange(&mut engine, &mut Pictures::default());
        engine
            .news
            .push_back(News::NotOpened("This is not a video.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        // It did not open, so the one before can be worked on again.
        change(&mut desk);
        assert!(!desk.may_quit());
    }

    #[test]
    fn opening_can_be_given_up() {
        let (mut desk, mut engine) = desk_with_clip();
        desk.open_file("on a dead drive.mp4".into());
        desk.stop_opening();
        assert!(desk.busy().is_none() && desk.session_mut().is_some());
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(engine.jobs.last(), Some(&Job::StopOpening));
    }

    #[test]
    fn following_stops_before_another_file_opens() {
        let (mut desk, mut engine) = desk_with_clip();
        let session = desk.session_mut().unwrap();
        session.skip_length();
        session.track(0, circle(place(0)));
        desk.open_file("other.mp4".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(engine.jobs.contains(&Job::StopFollowing));
        // Steps already on their way are not kept either.
        engine
            .news
            .push_back(News::Step(step(0, Ok(tracked(0, 0, 0)))));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.session().unwrap().object().marks.is_empty());
    }

    #[test]
    fn following_stops_before_saving_and_leaving() {
        let (mut desk, mut engine) = desk_with_clip();
        let session = desk.session_mut().unwrap();
        session.skip_length();
        session.track(0, circle(place(0)));
        session.follow_step(&step(0, Ok(tracked(0, 0, 0))));
        desk.quit();
        assert!(desk.session().unwrap().is_following());
        desk.save_and_leave();
        assert!(!desk.session().unwrap().is_following());
        desk.save_to("mine.motion".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.may_quit());
    }

    #[test]
    fn finding_a_missing_video_asks_about_unsaved_work_first() {
        let (mut desk, mut engine) = desk_with_clip();
        engine.news.push_back(News::VideoMissing(waiting(None)));
        desk.exchange(&mut engine, &mut Pictures::default());
        change(&mut desk);
        desk.open_file("moved.mp4".into());
        assert_eq!(desk.leaving(), Some(&Leaving::Open("moved.mp4".into())));
        desk.leave_without_saving();
        desk.exchange(&mut engine, &mut Pictures::default());
        let attach = Job::Attach {
            waiting: waiting(None),
            video: "moved.mp4".into(),
        };
        assert_eq!(engine.jobs.last(), Some(&attach));
    }

    #[test]
    fn pictures_of_the_clip_before_are_not_shown() {
        let (mut desk, mut engine) = desk_with_clip();
        let mut pictures = Pictures::default();
        let image = Yuv::new(2, 2, vec![0; 6]).unwrap();
        engine
            .news
            .push_back(News::Picture(Picture { frame: 0, image }));
        desk.exchange(&mut engine, &mut pictures);
        assert!(pictures.get(0).is_some());
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut pictures);
        assert!(pictures.get(0).is_none());
    }

    fn left_behind(id: u64) -> LeftBehind {
        LeftBehind {
            id,
            time: std::time::SystemTime::UNIX_EPOCH,
            work: Ok(Box::new(opened().project)),
        }
    }

    fn recovered(id: u64) -> Box<NoVideo> {
        Box::new(NoVideo {
            project: opened().project,
            file: None,
            recovered: Some(id),
            why: None,
        })
    }

    #[test]
    fn work_left_behind_is_on_offer_until_it_is_open_and_then_unsaved() {
        let (mut desk, mut engine) = (Desk::default(), Fake::default());
        desk.offer(vec![left_behind(3), left_behind(4)]);
        desk.recover(4);
        assert!(desk.offered().is_empty());
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(engine.jobs, [Job::Recover(recovered(4))]);
        engine.news.push_back(News::VideoMissing(recovered(4)));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.missing().is_some() && desk.offered().is_empty());
        // The user cannot find the video now.
        desk.forget_missing();
        assert_eq!(desk.offered().len(), 2);
        assert_eq!(desk.take_decisions(), []);

        desk.recover(4);
        let found = Opened {
            recovered: Some(4),
            ..opened()
        };
        engine.news.push_back(News::Opened(Box::new(found)));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.take_decisions(), [Decision::Recovered(4)]);
        assert!(desk.offered().is_empty() && !desk.may_quit());
        // Saving asks where, and must not write over the copy.
        desk.save();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
    }

    #[test]
    fn recovering_asks_about_the_work_that_is_open_first() {
        let (mut desk, mut engine) = desk_with_clip();
        desk.offer(vec![left_behind(3)]);
        change(&mut desk);
        desk.recover(3);
        assert_eq!(desk.leaving(), Some(&Leaving::Recover(3)));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(engine.jobs.is_empty());
        desk.stay();
        assert_eq!(desk.offered().len(), 1);
    }

    #[test]
    fn work_left_behind_can_be_discarded_or_left() {
        let mut desk = Desk::default();
        desk.offer(vec![left_behind(3), left_behind(4)]);
        desk.discard(3);
        assert_eq!(desk.offered(), [left_behind(4)]);
        desk.recover_later();
        assert!(desk.offered().is_empty());
        let decided = [Decision::Discard(3), Decision::Later];
        assert_eq!(desk.take_decisions(), decided);
    }
}
