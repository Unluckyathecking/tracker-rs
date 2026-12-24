//! Writes projects and tables, but not over what somebody else has saved.

use super::share;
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
    /// can change by itself, or stay when it should not. Not even that can be told
    /// while something else keeps the file from being read.
    pub fn is_unchanged(&self, file: &Path) -> io::Result<bool> {
        match share::project_in(file) {
            Ok(now) => Ok(self.projects().get(file) == Some(&now)),
            Err(ProjectError::Io(why)) if why.kind() == io::ErrorKind::NotFound => Ok(true),
            Err(ProjectError::Io(why)) => Err(why),
            // It is no longer one of our projects.
            Err(_) => Ok(false),
        }
    }

    /// The news that a file may not be written, if that is so.
    pub fn check(&self, to: &Path, version: Version) -> Result<(), News> {
        let to = to.to_owned();
        match self.is_unchanged(&to) {
            Ok(true) => Ok(()),
            Ok(false) => Err(News::ChangedElsewhere { to, version }),
            Err(why) => Err(not_written(&why)),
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
    if !replace && let Err(news) = seen.check(&to, version) {
        return news;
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

pub fn not_written(why: &io::Error) -> News {
    News::Failed(format!(
        "The file could not be saved. If it is open in another program, close it there and try again. ({why})"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::project;

    /// As when a virus scanner or a copying program holds it for a moment. Nobody
    /// knows then whether it was changed. A folder cannot be read on any system.
    #[test]
    fn a_file_that_cannot_be_read_now_is_not_said_to_have_changed() {
        let folder = tempfile::tempdir().unwrap();
        let version = Version {
            clip: 1,
            revision: 1,
        };
        let to = folder.path().to_owned();
        let news = save(&project(), to, version, false, &LastSeen::default());
        assert!(
            matches!(&news, News::Failed(why) if why.contains("try again")),
            "{news:?}"
        );
    }
}
