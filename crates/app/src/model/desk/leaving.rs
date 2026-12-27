//! Leaving the open clip or the program, which may lose work or have to wait for files.

use super::{Busy, Desk, Job, Leaving, Missing, Request, Session, is_foreign, is_project};

impl Desk {
    /// What is waiting for an answer about unsaved work.
    pub fn leaving(&self) -> Option<&Leaving> {
        self.leaving.as_ref()
    }

    /// What is lost by going on to another run without saving this one, if that is what
    /// waits. A clip with a file loses only what is new since then.
    pub fn leaves_behind(&self) -> Option<&'static str> {
        let is_open = matches!(
            self.leaving,
            Some(Leaving::Open(_) | Leaving::OpenSeveral(_))
        );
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

    pub fn quit(&mut self) {
        self.leave(Leaving::Quit);
    }

    /// Whether the window may close now.
    pub fn may_quit(&self) -> bool {
        !self.has_unsaved_work() && self.writing.is_empty()
    }

    pub(super) fn leave(&mut self, to: Leaving) {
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
                    // The video may be inside a file of another program.
                    Some(Missing::Of(waiting)) if !is_project(&path) => Job::Attach {
                        waiting: waiting.clone(),
                        video: path,
                    },
                    Some(Missing::OfForeign(waiting))
                        if !is_project(&path) && !is_foreign(&path) =>
                    {
                        Job::Import {
                            file: waiting.file.clone(),
                            video: path,
                        }
                    }
                    _ => Job::Open(path),
                });
            }
            Leaving::OpenSeveral(paths) => {
                // Any of them shows where the pictures of a project are.
                if let Some(Missing::Of(_)) = &self.missing
                    && let Some(path) = paths.first()
                {
                    return self.go(Leaving::Open(path.clone()));
                }
                self.busy = Some(Busy::Opening);
                self.jobs.push(Job::OpenSeveral(paths));
            }
            Leaving::Recover(id) => self.find_video_of(id),
            Leaving::Sample => {
                self.busy = Some(Busy::MakingSample);
                self.jobs.push(Job::Sample);
            }
            Leaving::Quit => self.requests.push(Request::Quit),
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

    pub(super) fn go_on_leaving(&mut self) {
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
