//! Folders for videos that came in one file with their project.
//!
//! They are in the user's own data folder. The one for temporary files can be shared
//! with others, kept in memory, or cleared while a video is open. Beside each folder
//! is a file that is locked for as long as the program uses it. The system lets go of
//! that lock however the program ends, so a folder without one was left by a crash.

use crate::NAME;
use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const LOCK: &str = "lock";

/// A folder for one video, which goes when this does.
#[derive(Debug)]
pub struct Place {
    folder: PathBuf,
    lock: PathBuf,
    _held: File,
}

/// Where the folders go.
pub fn folder() -> io::Result<PathBuf> {
    let folder = folder_from(|name| std::env::var_os(name));
    folder.ok_or_else(|| io::Error::other("This computer has no folder for it."))
}

fn folder_from(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    // The systems say to ignore any that does not start at the root.
    let path = |name| {
        let path = variable(name).map(PathBuf::from);
        path.filter(|path| path.is_absolute())
    };
    let data = if cfg!(windows) {
        path("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        path("HOME")?.join("Library/Application Support")
    } else {
        path("XDG_STATE_HOME").or_else(|| Some(path("HOME")?.join(".local/state")))?
    };
    Some(data.join(NAME).join("opened"))
}

/// Nobody else on this computer may look into it.
fn private() -> DirBuilder {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
}

impl Place {
    /// Make a new folder within `all`, which is made too if it is not there.
    pub fn new(all: &Path) -> io::Result<Self> {
        const TRIES: usize = 100;
        private().recursive(true).create(all)?;
        for _ in 0..TRIES {
            let name = format!("{:016x}", RandomState::new().build_hasher().finish());
            if let Some(place) = Self::make(all.join(name))? {
                return Ok(place);
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// Make this folder, unless another window is just clearing it away.
    fn make(folder: PathBuf) -> io::Result<Option<Self>> {
        let lock = folder.with_extension(LOCK);
        let held = File::options().write(true).create_new(true).open(&lock)?;
        // Some shared folders have no locks. Nothing there is ever swept away.
        let is_taken = matches!(held.try_lock(), Err(TryLockError::WouldBlock));
        // It may just have been taken for one that was left behind.
        if is_taken || !lock.try_exists()? {
            return Ok(None);
        }
        // One that is there already is not ours to clear away.
        if let Err(why) = private().create(&folder) {
            clear(&folder, &lock);
            return Err(why);
        }
        Ok(Some(Self {
            folder,
            lock,
            _held: held,
        }))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for Place {
    /// If something still uses the video, the lock stays for [`sweep`] to find.
    fn drop(&mut self) {
        clear(&self.folder, &self.lock);
    }
}

fn clear(folder: &Path, lock: &Path) {
    let folder = fs::canonicalize(folder).unwrap_or(folder.into());
    match fs::remove_dir_all(folder) {
        Err(why) if why.kind() != ErrorKind::NotFound => {}
        _ => {
            let _ = fs::remove_file(lock);
        }
    }
}

/// Remove what crashes left within `all`. Nothing depends on it, and what cannot be
/// removed now may be the next time.
pub fn sweep(all: &Path) {
    for entry in fs::read_dir(all).into_iter().flatten().flatten() {
        let lock = entry.path();
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if !is_file || !is_lock(&lock) {
            continue;
        }
        let Ok(held) = File::options().write(true).open(&lock) else {
            continue;
        };
        if held.try_lock().is_ok() {
            clear(&lock.with_extension(""), &lock);
        }
    }
}

/// Whether a file has a name that [`Place::new`] gives. Nothing else is touched.
fn is_lock(path: &Path) -> bool {
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    path.extension().is_some_and(|ending| ending == LOCK)
        && stem.is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(all: &Path) -> usize {
        fs::read_dir(all).unwrap().count()
    }

    #[test]
    fn a_place_is_private_and_leaves_nothing_behind() {
        let all = tempfile::tempdir().unwrap();
        let all = all.path().join("new").join("opened");
        let (one, other) = (Place::new(&all).unwrap(), Place::new(&all).unwrap());
        assert_ne!(one.folder(), other.folder());
        #[cfg(unix)]
        for folder in [&all, one.folder()] {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(folder).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        fs::write(one.folder().join("video"), "pictures").unwrap();
        drop(one);
        assert!(other.folder().is_dir());
        drop(other);
        assert_eq!(count(&all), 0);
    }

    #[test]
    fn a_folder_that_is_there_already_is_left_alone() {
        let all = tempfile::tempdir().unwrap();
        let folder = all.path().join("0123456789abcdef");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("essay"), "essay").unwrap();
        assert!(Place::make(folder.clone()).is_err());
        assert!(folder.join("essay").is_file());
        // Or it would be swept away the next time.
        assert_eq!(count(all.path()), 1);
    }

    /// As the system leaves them when the program is ended: there, but not locked.
    #[test]
    fn what_a_crash_left_is_swept_away_and_nothing_else() {
        let all = tempfile::tempdir().unwrap();
        let all = all.path();
        let in_use = Place::new(all).unwrap();
        for name in ["0123456789abcdef", "00000000000000aa", "notes"] {
            fs::write(all.join(name).with_extension(LOCK), "").unwrap();
            fs::create_dir(all.join(name)).unwrap();
            fs::write(all.join(name).join("video"), "pictures").unwrap();
        }
        sweep(all);
        assert!(in_use.folder().is_dir());
        assert!(all.join("notes/video").is_file() && all.join("notes.lock").is_file());
        assert_eq!(count(all), 4);
        sweep(&all.join("missing"));
    }

    /// Somebody else could have put one there to have its contents removed.
    #[cfg(unix)]
    #[test]
    fn sweeping_does_not_follow_a_link() {
        let all = tempfile::tempdir().unwrap();
        let mine = tempfile::tempdir().unwrap();
        fs::write(mine.path().join("essay"), "essay").unwrap();
        let link = all.path().join("0123456789abcdef");
        std::os::unix::fs::symlink(mine.path(), &link).unwrap();
        fs::write(link.with_extension(LOCK), "").unwrap();
        sweep(all.path());
        assert!(mine.path().join("essay").is_file());
    }

    #[test]
    fn the_folder_is_the_users_own() {
        let root = if cfg!(windows) { "C:\\me" } else { "/me" };
        let found = folder_from(|_| Some(root.into())).unwrap();
        assert!(found.starts_with(root) && found.ends_with("opened"));
        assert_eq!(folder_from(|_| None), None);
        assert_eq!(folder_from(|_| Some("me".into())), None);
    }
}
