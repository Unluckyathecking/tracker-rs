//! Writes projects and tables, but not over what somebody else has saved.

use crate::model::{News, Version};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tracker_core::project::{Project, ProjectError, write_whole};

/// Project files as this window last read or wrote them.
#[derive(Clone, Default)]
pub struct LastSeen(Arc<Mutex<HashMap<PathBuf, Project>>>);

impl LastSeen {
    fn projects(&self) -> MutexGuard<'_, HashMap<PathBuf, Project>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, file: PathBuf, project: Project) {
        self.projects().insert(file, project);
    }

    /// Whether saving here loses nothing. Compares what is in the file, as its time
    /// can change by itself, or stay when it should not.
    fn is_unchanged(&self, file: &Path) -> bool {
        match Project::open(file) {
            Ok(now) => self.projects().get(file) == Some(&now),
            Err(ProjectError::Io(why)) => why.kind() == io::ErrorKind::NotFound,
            // It is no longer one of our projects.
            Err(_) => false,
        }
    }
}

/// Save a project. Unless it may `replace` what is there, it leaves alone a file that
/// was changed since this window saw it.
///
/// A change made while this is writing, which takes milliseconds, is replaced all the
/// same. Only a lock could prevent that, and not every network drive has them.
pub fn save(
    project: &Project,
    to: PathBuf,
    version: Version,
    replace: bool,
    seen: &LastSeen,
) -> News {
    let bytes = match project.to_bytes() {
        Ok(bytes) => bytes,
        Err(why) => return News::Failed(why.to_string()),
    };
    if !replace && !seen.is_unchanged(&to) {
        return News::ChangedElsewhere { to, version };
    }
    if let Err(why) = write_whole(&to, &bytes) {
        return not_written(&why);
    }
    // Read back, as that is what it will be compared with.
    if let Ok(project) = Project::from_bytes(&bytes) {
        seen.set(to.clone(), project);
    }
    News::Saved { to, version }
}

pub fn save_table(text: &str, to: PathBuf) -> News {
    match write_whole(&to, text.as_bytes()) {
        Ok(()) => News::TableSaved(to),
        Err(why) => not_written(&why),
    }
}

fn not_written(why: &io::Error) -> News {
    News::Failed(format!(
        "The file could not be saved. If it is open in another program, close it there and try again. ({why})"
    ))
}
