//! Writes projects, tables and pictures of the graph, but not over what somebody else has saved.

use crate::model::{News, TableToSave, Version};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tracker_core::export::{Picture, PictureFormat};
use tracker_core::project::{Project, ProjectError, write_whole};

/// Project files as one clip in this window last read or wrote them.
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
    fn is_unchanged(&self, file: &Path) -> io::Result<bool> {
        match Project::open(file) {
            Ok(now) => Ok(self.projects().get(file) == Some(&now)),
            Err(ProjectError::Io(why)) if why.kind() == io::ErrorKind::NotFound => Ok(true),
            Err(ProjectError::Io(why)) => Err(why),
            // It is no longer one of our projects.
            Err(_) => Ok(false),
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
    let may_write = if replace {
        Ok(true)
    } else {
        seen.is_unchanged(&to)
    };
    match may_write {
        Ok(true) => {}
        Ok(false) => return News::ChangedElsewhere { to, version },
        Err(why) => return not_written(&why),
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

pub fn save_table(table: &TableToSave, to: PathBuf) -> News {
    let bytes = match (table.format.write)(&table.table, &table.origin) {
        Ok(bytes) => bytes,
        Err(why) => return News::Failed(why),
    };
    match write_whole(&to, &bytes) {
        Ok(()) => News::TableSaved(to),
        Err(why) => not_written(&why),
    }
}

pub fn save_picture(picture: &Picture, format: &PictureFormat, to: PathBuf) -> News {
    let bytes = match (format.write)(picture) {
        Ok(bytes) => bytes,
        Err(why) => return News::Failed(why),
    };
    match write_whole(&to, &bytes) {
        Ok(()) => News::PictureSaved(to),
        Err(why) => not_written(&why),
    }
}

fn not_written(why: &io::Error) -> News {
    News::Failed(format!(
        "The file could not be saved. If it is open in another program, close it there and try again. ({why})"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{followed, project, session};
    use tracker_core::export::Format;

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

    #[test]
    fn a_picture_that_cannot_be_made_replaces_nothing() {
        static FAULTY: PictureFormat = PictureFormat {
            name: "Faulty",
            ending: "faulty",
            write: |_| Err("There is too much.".into()),
        };
        let folder = tempfile::tempdir().unwrap();
        let to = folder.path().join("a.faulty");
        std::fs::write(&to, "mine").unwrap();
        let news = save_picture(&followed(0..0).picture(true).unwrap(), &FAULTY, to.clone());
        assert!(matches!(&news, News::Failed(why) if why == "There is too much."));
        assert_eq!(std::fs::read_to_string(to).unwrap(), "mine");
    }

    /// A workbook can be too big to make. The user has to hear why, and to keep what
    /// was in the file before.
    #[test]
    fn a_table_that_cannot_be_made_replaces_nothing() {
        static FAULTY: Format = Format {
            name: "Faulty",
            ending: "faulty",
            write: |_, _| Err("There is too much.".into()),
        };
        let folder = tempfile::tempdir().unwrap();
        let to = folder.path().join("a.faulty");
        std::fs::write(&to, "mine").unwrap();
        let table = session().table_for_file(&FAULTY);
        let news = save_table(&table, to.clone());
        assert!(matches!(&news, News::Failed(why) if why == "There is too much."));
        assert_eq!(std::fs::read_to_string(to).unwrap(), "mine");
    }
}
