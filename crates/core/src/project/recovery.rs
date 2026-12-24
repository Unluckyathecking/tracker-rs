//! Copies of unsaved work, for after a crash.
//!
//! Each open window keeps its copy in a folder of its own, and holds a lock beside it
//! that the system lets go of when the program ends, however it ends. So a copy
//! that nobody has locked was left behind.
//!
//! A copy is an ordinary project file and passes the same checks. Like any other
//! it holds only the name of its video, and there is nothing beside it to find. So
//! after recovering one the student has to choose the video again. Show them the
//! name: [`super::Clip::check`] refuses a video that does not fit, but another one
//! from the same camera can fit too.

use super::write::any_number;
use super::{Project, ProjectError};
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fs::{self, DirBuilder, DirEntry, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A change should not wait longer than this for [`WorkingCopy::keep`].
pub const KEEP_WITHIN: Duration = Duration::from_secs(3);

const COPY: &str = "project.json";
/// Follows the name of the folder that it belongs to.
const LOCK: &str = ".lock";

/// The copy of what is open in one window.
///
/// Dropping it leaves the copy where it is, because that also happens when the
/// program fails. Call [`WorkingCopy::discard`] when the window closes normally.
#[derive(Debug)]
pub struct WorkingCopy {
    place: Place,
    /// What need not be written again.
    kept: Option<Project>,
}

/// A copy that a crash left behind. Until this is dropped, no other window is
/// offered the same one.
#[derive(Debug)]
pub struct Recoverable {
    /// When it was last written.
    pub time: SystemTime,
    /// Holds the name of the video, or says why the copy cannot be read.
    pub project: Result<Project, ProjectError>,
    place: Place,
}

/// A folder that no other window uses for as long as this exists.
#[derive(Debug)]
struct Place {
    folder: PathBuf,
    lock: PathBuf,
    held: File,
}

impl WorkingCopy {
    /// Make room for the copy of a new window. `folder` is for nothing else, and
    /// belongs in the user's own data folder on this computer. It is made if it is
    /// not there, for this user only.
    ///
    /// After an error nothing is being kept. Tell the student, and carry on.
    pub fn new(folder: &Path) -> io::Result<Self> {
        private().recursive(true).create(folder)?;
        Ok(Self {
            place: Place::new(folder)?,
            kept: None,
        })
    }

    /// Write the work down, if it has changed. This waits for the disk, so it is
    /// better not done where the window is drawn. After an error, the copy before
    /// is still there.
    pub fn keep(&mut self, project: &Project) -> Result<(), ProjectError> {
        if self.kept.as_ref() != Some(project) {
            project.save(&self.place.copy())?;
            self.kept = Some(project.clone());
        }
        Ok(())
    }

    /// Say what the student's own file holds, after saving it or opening it, and what
    /// is open `now`. If that is the same, there is nothing to recover until it changes.
    /// If the student went on working during the save, it is kept.
    pub fn saved(&mut self, saved: &Project, now: &Project) -> Result<(), ProjectError> {
        if saved == now {
            self.place.remove_copy()?;
            self.kept = Some(now.clone());
            return Ok(());
        }
        // Write it even if it was the last to be kept, as that copy may be gone: the
        // student can have gone back to what an earlier save held.
        self.kept = None;
        self.keep(now)
    }

    /// Leave nothing behind.
    pub fn discard(self) -> io::Result<()> {
        self.place.remove()
    }
}

impl Recoverable {
    /// The work, and its copy for the window it opens in. A second crash straight
    /// away loses nothing.
    pub fn open(self) -> Result<(Project, WorkingCopy), ProjectError> {
        let project = self.project?;
        let copy = WorkingCopy {
            place: self.place,
            kept: Some(project.clone()),
        };
        Ok((project, copy))
    }

    pub fn discard(self) -> io::Result<()> {
        self.place.remove()
    }
}

/// What crashes left behind.
#[derive(Debug, Default)]
pub struct LeftBehind {
    /// The latest first. Offer to discard one that cannot be read only if it is
    /// [`ProjectError::Damaged`]. A newer version of the program can read a
    /// [`ProjectError::Newer`] one, and other errors may pass.
    pub copies: Vec<Recoverable>,
    /// Why others could not be looked at, one for each. They may hold work, so tell
    /// the student. They are left as they are.
    pub out_of_reach: Vec<io::Error>,
}

/// Look for copies that crashes left behind. This reads them all, so it is better not
/// done where the window is drawn.
pub fn recoverable(folder: &Path) -> io::Result<LeftBehind> {
    let mut found = LeftBehind::default();
    let entries = match fs::read_dir(folder) {
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(found),
        entries => entries?,
    };
    let mut names = BTreeSet::new();
    for entry in entries {
        match entry.and_then(|entry| name_of_place(&entry)) {
            Ok(name) => names.extend(name),
            // Another window has just tidied it away.
            Err(why) if why.kind() == ErrorKind::NotFound => {}
            Err(why) => found.out_of_reach.push(why),
        }
    }
    for name in names {
        match look(folder, &name) {
            Ok(one) => found.copies.extend(one),
            Err(why) => found.out_of_reach.push(why),
        }
    }
    found.copies.sort_by_key(|one| Reverse(one.time));
    Ok(found)
}

/// The place that a folder or a lock belongs to. Nothing else is ever touched.
fn name_of_place(entry: &DirEntry) -> io::Result<Option<String>> {
    let file = entry.file_name();
    let Some(file) = file.to_str() else {
        return Ok(None);
    };
    let name = file.strip_suffix(LOCK).unwrap_or(file);
    let is_ours = name.len() == 16
        && name.bytes().all(|b| b.is_ascii_hexdigit())
        && entry.file_type()?.is_dir() == (name == file);
    Ok(is_ours.then(|| name.to_owned()))
}

/// The copy in one place, if there is one that no window is using.
fn look(folder: &Path, name: &str) -> io::Result<Option<Recoverable>> {
    match Place::left_behind(folder, name) {
        Ok(Some(place)) => place.offer(),
        Ok(None) => Ok(None),
        // There was no work here, or a window is just closing: the copy goes before
        // the lock does.
        Err(_) if is_missing(&folder.join(name).join(COPY)) => Ok(None),
        Err(why) => Err(why),
    }
}

impl Place {
    fn new(folder: &Path) -> io::Result<Self> {
        const TRIES: usize = 100;
        let mut last = ErrorKind::AlreadyExists.into();
        for _ in 0..TRIES {
            match Self::claim(folder, &format!("{:016x}", any_number())) {
                Err(why) if is_taken(&why) => last = why,
                done => return done,
            }
        }
        Err(last)
    }

    fn claim(folder: &Path, name: &str) -> io::Result<Self> {
        let place = Self::at(folder, name, OpenOptions::new().create_new(true))?;
        // Until it is locked, another window can take it for an old one with nothing
        // to it, and tidy it away. So is it still there, now that nobody else can?
        let ready = place.held.try_lock().map_err(io::Error::from);
        let ready = ready.and_then(|()| fs::symlink_metadata(&place.lock));
        if let Err(why) = ready.and_then(|_| private().create(&place.folder)) {
            let _ = fs::remove_file(&place.lock);
            return Err(why);
        }
        Ok(place)
    }

    /// `None` if a window is using it.
    fn left_behind(folder: &Path, name: &str) -> io::Result<Option<Self>> {
        let place = match Self::at(folder, name, &mut OpenOptions::new()) {
            Err(why) if why.kind() == ErrorKind::NotFound => {
                let own = folder.join(name);
                if is_missing(&own.join(COPY)) {
                    // Never make a lock here. A new window that has just lost this one
                    // would take it for its own.
                    let _ = fs::remove_dir_all(own);
                    return Ok(None);
                }
                // Work is not lost because its lock is.
                Self::at(folder, name, OpenOptions::new().create(true))?
            }
            place => place?,
        };
        match place.held.try_lock() {
            Ok(()) => Ok(Some(place)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(why)) => Err(why),
        }
    }

    /// Not locked yet.
    fn at(folder: &Path, name: &str, options: &mut OpenOptions) -> io::Result<Self> {
        let lock = folder.join(format!("{name}{LOCK}"));
        Ok(Self {
            folder: folder.join(name),
            held: options.write(true).truncate(false).open(&lock)?,
            lock,
        })
    }

    /// What was left here. If that is nothing, tidy up.
    fn offer(self) -> io::Result<Option<Recoverable>> {
        let copy = self.copy();
        match fs::symlink_metadata(&copy) {
            Err(why) if why.kind() == ErrorKind::NotFound => {
                let _ = self.remove();
                Ok(None)
            }
            Ok(found) if found.is_file() => Ok(Some(Recoverable {
                time: found.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                project: Project::open(&copy),
                place: self,
            })),
            Ok(_) => Err(io::Error::other("The copy is not a file.")),
            Err(why) => Err(why),
        }
    }

    fn copy(&self) -> PathBuf {
        self.folder.join(COPY)
    }

    fn remove_copy(&self) -> io::Result<()> {
        match fs::remove_file(self.copy()) {
            Err(why) if why.kind() == ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }

    fn remove(self) -> io::Result<()> {
        self.remove_copy()?;
        // What cannot be removed holds no work. The lock goes last, and while it is
        // held. While Windows removes something it denies all access to it, just as
        // it does for what belongs to someone else. So whoever cannot open the lock
        // has to find that the copy is gone for certain.
        let _ = fs::remove_dir_all(&self.folder);
        let _ = fs::remove_file(&self.lock);
        Ok(())
    }
}

fn is_missing(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|why| why.kind() == ErrorKind::NotFound)
}

/// Whether another window got there first. For a lock that is just being removed,
/// Windows can deny permission.
fn is_taken(why: &io::Error) -> bool {
    use ErrorKind::{AlreadyExists, NotFound, PermissionDenied, WouldBlock};
    matches!(
        why.kind(),
        AlreadyExists | NotFound | PermissionDenied | WouldBlock
    )
}

/// Makes folders that only this user can look into. Elsewhere than on Unix, that
/// follows from where they are.
fn private() -> DirBuilder {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
}
