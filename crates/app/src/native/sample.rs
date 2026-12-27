//! The program's own sample clip.

use super::scene;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tempfile::TempDir;
use tracker_core::demo;
use tracker_core::video::{Stop, VideoError};

/// The sample's file name. A project made from it can be opened after the clip
/// itself has been cleared away, because it can be made again.
pub const NAME: &str = "sample throw.mp4";

/// Makes the clip when it is first wanted, and removes it in the end.
#[derive(Clone, Default)]
pub struct Sample(Arc<Mutex<Option<TempDir>>>);

impl Sample {
    fn folder(&self) -> MutexGuard<'_, Option<TempDir>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The clip, made now if it is not there.
    pub fn clip(&self, stop: &Stop) -> Result<PathBuf, VideoError> {
        if let Some(path) = there(self.folder().as_ref()) {
            return Ok(path);
        }
        // Nothing may wait for this, as ffmpeg can take for ever.
        let new = private_folder("sample-")?;
        demo::film(&new.path().join(NAME), scene::picture, stop)?;
        let mut folder = self.folder();
        // One made meanwhile may be open by now, so it stays.
        if let Some(path) = there(folder.as_ref()) {
            return Ok(path);
        }
        Ok(folder.insert(new).path().join(NAME))
    }

    /// Whether this is the clip made here. A name alone does not say so.
    pub fn is(&self, path: &Path) -> bool {
        let folder = self.folder();
        folder.as_ref().is_some_and(|f| path == f.path().join(NAME))
    }
}

/// The clip in this folder, unless it has been cleared away.
fn there(folder: Option<&TempDir>) -> Option<PathBuf> {
    let path = folder?.path().join(NAME);
    path.is_file().then_some(path)
}

/// The folder for temporary files can be shared with others, who could put a file
/// or a link where one is about to be written. So use a new folder with a name that
/// nobody can guess, and keep others out of it.
pub fn private_folder(prefix: &str) -> io::Result<TempDir> {
    let mut folder = tempfile::Builder::new();
    folder.prefix(prefix);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        folder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    folder.tempdir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_sample_is_made_once_in_a_folder_of_its_own() {
        let (one, other) = (Sample::default(), Sample::default());
        let stop = Stop::default();
        let path = one.clip(&stop).unwrap();
        assert_eq!(one.clip(&stop).unwrap(), path);
        assert!(one.is(&path) && !other.is(&path));
        let folder = path.parent().unwrap();
        assert_ne!(other.clip(&stop).unwrap().parent(), Some(folder));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(folder).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        // Cleared away by the system, as happens to temporary files.
        fs::remove_file(&path).unwrap();
        let again = one.clip(&stop).unwrap();
        assert!(again.is_file());
        drop(one);
        assert!(!again.exists());
    }

    #[test]
    fn a_file_with_the_same_name_is_not_the_sample() {
        let sample = Sample::default();
        assert!(!sample.is(Path::new(NAME)));
        sample.clip(&Stop::default()).unwrap();
        assert!(!sample.is(Path::new(NAME)));
    }
}
