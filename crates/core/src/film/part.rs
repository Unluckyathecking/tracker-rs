//! Writing beside where the film will be, and moving it there once it is whole.

use super::{Film, FilmError, Kind};
use crate::project::{flush, part_names};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// A file or folder that is removed unless it is finished.
pub struct Part(PathBuf);

impl Part {
    pub fn beside(to: &Path, kind: Kind) -> io::Result<Self> {
        let mut taken = ErrorKind::AlreadyExists.into();
        for name in part_names() {
            let path = to.with_file_name(name);
            let made = match kind {
                Kind::Pictures => fs::create_dir(&path),
                _ => File::create_new(&path).map(drop),
            };
            match made {
                Err(why) if why.kind() == ErrorKind::AlreadyExists => taken = why,
                made => return made.map(|()| Self(path)),
            }
        }
        Err(taken)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Give it its name. What had that name is replaced, so look first with [`check`].
    pub fn finish(self, to: &Path) -> io::Result<()> {
        if self.0.is_dir() {
            // Windows does not put a folder in the place of another, even an empty one.
            // This fails if there is none, or if something is in it.
            let _ = fs::remove_dir(to);
        } else {
            flush(&OpenOptions::new().write(true).open(&self.0)?)?;
        }
        fs::rename(&self.0, to)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        // Once finished it is not there. Otherwise whatever went wrong is worth telling
        // and this is not.
        let _ = if self.0.is_dir() {
            fs::remove_dir_all(&self.0)
        } else {
            fs::remove_file(&self.0)
        };
    }
}

/// Whether the film may go there.
pub fn check(to: &Path, film: &Film) -> Result<(), FilmError> {
    let name = |path: &Path| path.to_string_lossy().into_owned();
    if let Some(ending) = film.kind.ending() {
        let found = to.extension().unwrap_or_default();
        if !found.eq_ignore_ascii_case(ending) {
            return Err(FilmError::Ending(ending));
        }
    }
    if let Some(folder) = to.parent().filter(|folder| !folder.is_dir()) {
        return Err(FilmError::NoFolder(name(folder)));
    }
    // A link counts, wherever it leads.
    let Ok(found) = fs::symlink_metadata(to) else {
        return Ok(());
    };
    // The same file can go by several names.
    let real = |path: &Path| path.canonicalize().ok();
    if real(to).is_some_and(|to| real(&film.video.path) == Some(to)) {
        return Err(FilmError::IsTheClip);
    }
    let free = if film.kind == Kind::Pictures {
        found.is_dir() && fs::read_dir(to)?.next().is_none()
    } else {
        film.replace && !found.is_dir() && !found.permissions().readonly()
    };
    free.then_some(())
        .ok_or_else(|| FilmError::Exists(name(to)))
}
