//! Saving one file that holds the project and its video. That can take minutes, so it
//! shows how far it is and can be stopped.

use super::{Desk, Job, Leaving, Session, name};
use std::path::{Path, PathBuf};

/// The largest file that most emails can carry. Many stop at 25 MB, and a file grows
/// by a third on its way.
const MOST_FOR_EMAIL: u64 = 18_000_000;

/// A video on its way into a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copying {
    /// How much of it is done.
    pub percent: u8,
    /// The user no longer wants it.
    pub is_stopping: bool,
}

impl Desk {
    pub fn copying(&self) -> Option<Copying> {
        self.copying
    }

    /// Whether one file can be saved now: a clip is open, and nothing is being written.
    pub fn can_share(&self) -> bool {
        self.open.is_some() && self.busy.is_none() && self.writing == 0
    }

    /// Save the project and its video in one file that the user chose. The project's
    /// own file stays the one that is saved to.
    pub fn share_to(&mut self, to: PathBuf) {
        if let Some(session) = &self.open {
            let project = Box::new(session.project().clone());
            self.jobs.push(Job::Share { project, to });
            self.writing += 1;
        }
    }

    pub fn stop_copying(&mut self) {
        if let Some(copying) = &mut self.copying {
            copying.is_stopping = true;
            self.jobs.push(Job::StopCopying);
        }
    }

    pub(super) fn copied(&mut self, percent: u8) {
        let is_stopping = self.copying.is_some_and(|c| c.is_stopping);
        self.copying = Some(Copying {
            percent,
            is_stopping,
        });
    }

    pub(super) fn shared(&mut self, file: &Path, size: u64) {
        let (name, size_told) = (name(file), megabytes(size));
        if size > MOST_FOR_EMAIL {
            self.problem = Some(format!(
                "Saved {name}. It is {size_told}, which is too large for most emails. Hand it in on your class page or through a shared folder."
            ));
        } else {
            self.notice = Some(format!("Saved {name} ({size_told})"));
        }
        if !self.would_lose_work() {
            self.go_on_leaving();
        }
    }

    pub(super) fn copy_stopped(&mut self, file: &Path) {
        self.stay();
        // A narrow window cuts the end off.
        self.notice = Some(format!("Not saved, as you stopped it: {}", name(file)));
    }

    /// Close without what is unsaved. A file that is still being written is another
    /// matter, and is asked about by itself. The work stays until the window closes, as
    /// the answer may be to stay.
    pub(super) fn quit_without_saving(&mut self, has_been_asked: bool) {
        // Or more would be found after what is given up.
        self.with_session(Session::stop);
        self.given_up = self.version();
        self.open = None;
        if self.copying.is_some() && !has_been_asked {
            self.leave(Leaving::Quit);
        } else {
            self.writing = 0;
            self.go(Leaving::Quit);
        }
    }
}

fn megabytes(size: u64) -> String {
    format!("{} MB", size.div_ceil(1_000_000))
}
