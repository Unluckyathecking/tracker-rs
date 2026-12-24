//! Which files are being read at this moment.
//!
//! A drive that has stopped answering keeps ffmpeg waiting, so trying the same file
//! again waits for the one before, and says so if it takes too long. Opening gives up
//! on an ffmpeg that does not end soon after it is told to. One that is stuck may then
//! still be there when the file is tried again.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// How long to wait for a file. Reading one picture takes far less.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Clone, Default)]
pub struct InUse(Arc<(Mutex<Vec<PathBuf>>, Condvar)>);

/// The file counts as in use until this is dropped.
pub struct Using {
    files: InUse,
    path: PathBuf,
}

impl InUse {
    /// Read a file that is already open.
    pub fn now(&self, path: &Path) -> Using {
        let (paths, _) = &*self.0;
        let mut paths = paths.lock().unwrap_or_else(PoisonError::into_inner);
        paths.push(path.to_owned());
        self.using(path)
    }

    /// Read a file once nobody else does, or `None` if that does not come soon.
    pub fn once_free(&self, path: &Path) -> Option<Using> {
        let (paths, changed) = &*self.0;
        let paths = paths.lock().unwrap_or_else(PoisonError::into_inner);
        let taken = |paths: &mut Vec<PathBuf>| paths.iter().any(|p| p == path);
        let (mut paths, waited) = changed
            .wait_timeout_while(paths, PATIENCE, taken)
            .unwrap_or_else(PoisonError::into_inner);
        if waited.timed_out() {
            return None;
        }
        paths.push(path.to_owned());
        Some(self.using(path))
    }

    fn using(&self, path: &Path) -> Using {
        Using {
            files: self.clone(),
            path: path.to_owned(),
        }
    }
}

impl Drop for Using {
    fn drop(&mut self) {
        let (paths, changed) = &*self.files.0;
        let mut paths = paths.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = paths.iter().position(|p| *p == self.path) {
            paths.swap_remove(at);
        }
        changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn a_file_is_waited_for_but_not_for_ever() {
        let files = InUse::default();
        let (a, b) = (Path::new("a.mp4"), Path::new("b.mp4"));
        let using = files.now(a);
        assert!(files.once_free(b).is_some());
        assert!(files.once_free(a).is_none());
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            drop(using);
        });
        assert!(files.once_free(a).is_some());
        assert!(files.once_free(a).is_some());
    }
}
