//! Writes projects, tables and pictures of the graph, but not over what somebody else has saved.

use super::unpacked::{Is, Unpacked};
use crate::model::{News, Placed, TableToSave, Version};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tracker_core::export::{Picture, PictureFormat};
use tracker_core::project::{Clip, Project, ProjectError, write_whole};
use tracker_core::video::Stop;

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
///
/// A `video` that was inside a file of another program is put beside the project.
pub fn save(
    project: &Project,
    to: PathBuf,
    version: Version,
    replace: bool,
    seen: &LastSeen,
    video: Option<(&Unpacked, &Stop)>,
) -> News {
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
    let beside = match video
        .map(|(video, stop)| video.beside(&to, stop))
        .transpose()
    {
        Ok(beside) => beside,
        Err(why) => {
            return News::Failed(format!(
                "The project was not saved, because its video could not be put beside it. There \
                 may not be enough room there. Try again in another place. ({why})"
            ));
        }
    };
    let placed = beside.as_ref().map(|beside| Placed {
        name: file_name(&beside.path),
        is_there: beside.is != Is::Missing,
    });
    // It may have another name there.
    let renamed = placed.as_ref().map(|video| Project {
        clip: Clip {
            name: video.name.clone(),
            ..project.clip.clone()
        },
        ..project.clone()
    });
    let bytes = match write(renamed.as_ref().unwrap_or(project), &to) {
        Ok(bytes) => bytes,
        Err(news) => {
            // A video without its project is no use to anybody.
            if let Some(new) = beside.filter(|beside| beside.is == Is::New) {
                let _ = std::fs::remove_file(new.path);
            }
            return news;
        }
    };
    // Read back, as that is what it will be compared with.
    if let Ok(project) = Project::from_bytes(&bytes) {
        seen.set(to.clone(), project);
    }
    News::Saved {
        to,
        version,
        video: placed,
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn write(project: &Project, to: &Path) -> Result<Vec<u8>, News> {
    let bytes = project.to_bytes();
    let bytes = bytes.map_err(|why| News::Failed(why.to_string()))?;
    write_whole(to, &bytes).map_err(|why| not_written(&why))?;
    Ok(bytes)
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
    use crate::native::unpacked::testing::unpacked;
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
        let news = save(&project(), to, version, false, &LastSeen::default(), None);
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

    /// The first save makes the copy, so only that one may take it away again.
    #[test]
    fn a_project_that_cannot_be_written_leaves_no_video_behind() {
        let folder = tempfile::tempdir().unwrap();
        let version = Version {
            clip: 1,
            revision: 1,
        };
        let video = unpacked("clip.mp4", b"film");
        let save = |project: &Project| {
            let to = folder.path().join("a.motion");
            let video = Some((&video, &Stop::default()));
            save(project, to, version, true, &LastSeen::default(), video)
        };
        let mut faulty = project();
        faulty.clip.rate = f64::NAN;
        assert!(matches!(save(&faulty), News::Failed(_)));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
        assert!(matches!(save(&project()), News::Saved { .. }));
        assert!(matches!(save(&faulty), News::Failed(_)));
        assert!(folder.path().join("clip.mp4").is_file());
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
