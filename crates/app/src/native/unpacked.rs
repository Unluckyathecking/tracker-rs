//! Videos that came inside a file of another program.
//!
//! Such a video is put in a private folder that goes when nothing uses it any more, like
//! the sample clip. The user has no other file of it, so saving the project puts a copy
//! beside it, where the project looks for its video.

use super::sample::private_folder;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;
use tempfile::TempDir;
use tracker_core::import::{self, Foreign, ImportError};
use tracker_core::project::flush;
use tracker_core::video::Stop;

/// How many names to try beside a project.
const MOST_NAMES: usize = 1000;

/// A video out of a file. The last copy of this to go removes the video.
#[derive(Clone)]
pub struct Unpacked(Arc<Inner>);

struct Inner {
    video: PathBuf,
    /// Copies beside projects as they were left. They are not read again each time.
    copies: Mutex<Vec<(PathBuf, Looks)>>,
    _folder: TempDir,
}

/// What tells whether a file is still as it was, without reading it.
type Looks = (u64, Option<SystemTime>);

fn looks(file: &Path) -> io::Result<Looks> {
    let about = fs::metadata(file)?;
    Ok((about.len(), about.modified().ok()))
}

/// The video beside a project.
pub struct Beside {
    pub path: PathBuf,
    /// Whether it was put there just now.
    pub is_new: bool,
}

impl Unpacked {
    /// Take the video out of a file, if there is one.
    pub fn from(foreign: &mut dyn Foreign, stop: &Stop) -> Result<Option<Self>, ImportError> {
        let Some(name) = foreign.packed_video().map(usable) else {
            return Ok(None);
        };
        let folder = private_folder("unpacked-")?;
        let video = folder.path().join(name);
        import::unpack(foreign, &video, &|| !stop.is_stopped())?;
        Ok(Some(Self(Arc::new(Inner {
            video,
            copies: Mutex::default(),
            _folder: folder,
        }))))
    }

    pub fn video(&self) -> &Path {
        &self.0.video
    }

    /// See that the video is beside this project, under a name that no other file has.
    /// Nothing that is there already is changed. Gives `None` if the video itself has
    /// been cleared away, as the project can still be saved.
    pub fn beside(&self, project: &Path, stop: &Stop) -> io::Result<Option<Beside>> {
        let from = &self.0.video;
        let Ok((length, _)) = looks(from) else {
            return Ok(None);
        };
        let old = |path| Beside {
            path,
            is_new: false,
        };
        let folder = project.parent().unwrap_or(Path::new(""));
        if let Some(path) = self.copy_in(folder) {
            return Ok(Some(old(path)));
        }
        for number in 1..=MOST_NAMES {
            let path = folder.join(numbered(from, number));
            let is_new = match copy_new(from, &path, stop) {
                Ok(()) => true,
                Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {
                    if !is_same(from, length, &path, stop)? {
                        continue;
                    }
                    false
                }
                Err(why) => return Err(why),
            };
            if let Ok(looks) = looks(&path) {
                self.copies().push((path.clone(), looks));
            }
            return Ok(Some(Beside { path, is_new }));
        }
        Err(io::Error::other("Too many files there have its name."))
    }

    fn copies(&self) -> MutexGuard<'_, Vec<(PathBuf, Looks)>> {
        self.0.copies.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A copy put in this folder before, if it is still as it was.
    fn copy_in(&self, folder: &Path) -> Option<PathBuf> {
        let copies = self.copies();
        let is_there = |(path, left): &&(PathBuf, Looks)| {
            path.parent() == Some(folder) && looks(path).is_ok_and(|now| now == *left)
        };
        Some(copies.iter().find(is_there)?.0.clone())
    }
}

/// The name of a video, unless some system cannot have it. The project may be taken to
/// another computer later.
fn usable(name: &str) -> String {
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let is_device = DEVICES.iter().any(|one| stem.eq_ignore_ascii_case(one));
    let is_odd = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    // Room for a number.
    let fits = name.len() <= 200;
    if fits && !is_device && !name.contains(is_odd) && !name.ends_with(['.', ' ']) {
        return name.to_owned();
    }
    let ending = name.rsplit('.').next().unwrap_or_default();
    let is_plain = ending.len() <= 5 && ending.chars().all(|c| c.is_ascii_alphanumeric());
    format!("video.{}", if is_plain { ending } else { "mp4" })
}

/// `throw.mp4`, `throw 2.mp4` and so on.
fn numbered(video: &Path, number: usize) -> String {
    let name = video.file_name().unwrap_or_default().to_string_lossy();
    if number == 1 {
        return name.into_owned();
    }
    // It has an ending, or it would not be a video.
    let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, "mp4"));
    format!("{stem} {number}.{ending}")
}

/// Copy a file to where there is none. After an error there is none either.
fn copy_new(from: &Path, to: &Path, stop: &Stop) -> io::Result<()> {
    let mut read = File::open(from)?;
    let mut file = File::create_new(to)?;
    let copied = copy(&mut read, &mut file, stop).and_then(|()| flush(&file));
    drop(file);
    copied.inspect_err(|_| {
        // The first error is the one to tell.
        let _ = fs::remove_file(to);
    })
}

fn copy(from: &mut impl Read, to: &mut impl Write, stop: &Stop) -> io::Result<()> {
    let mut piece = vec![0; 1 << 20];
    loop {
        go_on(stop)?;
        match from.read(&mut piece)? {
            0 => return Ok(()),
            n => to.write_all(&piece[..n])?,
        }
    }
}

fn go_on(stop: &Stop) -> io::Result<()> {
    if stop.is_stopped() {
        return Err(io::Error::other("It was stopped."));
    }
    Ok(())
}

/// Whether another file has the same in it. One that cannot be read counts as different.
fn is_same(video: &Path, length: u64, other: &Path, stop: &Stop) -> io::Result<bool> {
    // Opening something like a pipe could wait for ever.
    let may_be = fs::metadata(other).is_ok_and(|about| about.is_file() && about.len() == length);
    if !may_be {
        return Ok(false);
    }
    let mut video = BufReader::new(File::open(video)?);
    let Ok(other) = File::open(other) else {
        return Ok(false);
    };
    let mut other = BufReader::new(other);
    let (mut here, mut there) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    let mut left = length;
    while left > 0 {
        go_on(stop)?;
        let n = usize::try_from(left).map_or(here.len(), |left| left.min(here.len()));
        video.read_exact(&mut here[..n])?;
        if other.read_exact(&mut there[..n]).is_err() || here[..n] != there[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

#[cfg(test)]
pub mod testing {
    use super::*;

    /// One with this in it.
    pub fn unpacked(name: &str, bytes: &[u8]) -> Unpacked {
        let folder = private_folder("unpacked-").unwrap();
        let video = folder.path().join(name);
        fs::write(&video, bytes).unwrap();
        Unpacked(Arc::new(Inner {
            video,
            copies: Mutex::default(),
            _folder: folder,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::testing::unpacked;
    use super::*;

    fn put(video: &Unpacked, project: &Path) -> (String, bool) {
        let put = video.beside(project, &Stop::default()).unwrap().unwrap();
        let name = put.path.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(put.path.parent(), project.parent());
        (name, put.is_new)
    }

    #[test]
    fn it_is_put_beside_a_project_once_and_replaces_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().join("a.motion");
        fs::write(folder.path().join("throw.mp4"), "mine").unwrap();
        fs::create_dir(folder.path().join("throw 2.mp4")).unwrap();
        let video = unpacked("throw.mp4", b"film");
        assert_eq!(put(&video, &project), ("throw 3.mp4".into(), true));
        assert_eq!(put(&video, &project), ("throw 3.mp4".into(), false));
        // Also when it does not know that it did so, as after the program was closed.
        let again = unpacked("throw.mp4", b"film");
        assert_eq!(put(&again, &project), ("throw 3.mp4".into(), false));
        // Something else changed that one.
        fs::write(folder.path().join("throw 3.mp4"), "other film").unwrap();
        assert_eq!(put(&video, &project), ("throw 4.mp4".into(), true));
        let read = |name: &str| fs::read(folder.path().join(name)).unwrap();
        assert_eq!(read("throw.mp4"), b"mine");
        assert_eq!(read("throw 3.mp4"), b"other film");
        assert_eq!(read("throw 4.mp4"), b"film");
    }

    #[test]
    fn a_copy_that_is_stopped_leaves_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let video = unpacked("throw.mp4", b"film");
        let stop = Stop::default();
        stop.stop();
        let put = video.beside(&folder.path().join("a.motion"), &stop);
        assert!(put.is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn it_goes_with_the_last_that_uses_it() {
        let video = unpacked("throw.mp4", b"film");
        let (path, other) = (video.video().to_owned(), video.clone());
        drop(video);
        assert!(path.exists());
        drop(other);
        assert!(!path.parent().unwrap().exists());
    }

    #[test]
    fn a_video_that_was_cleared_away_does_not_keep_the_project_from_being_saved() {
        let folder = tempfile::tempdir().unwrap();
        let video = unpacked("throw.mp4", b"film");
        fs::remove_file(video.video()).unwrap();
        let put = video.beside(&folder.path().join("a.motion"), &Stop::default());
        assert!(put.unwrap().is_none());
    }

    #[test]
    fn a_name_that_some_system_cannot_have_is_not_used() {
        for (name, used) in [
            ("throw 1.mp4", "throw 1.mp4"),
            ("Wurf ü.mov", "Wurf ü.mov"),
            ("console.avi", "console.avi"),
            ("a:b.mov", "video.mov"),
            ("con.mp4", "video.mp4"),
            ("COM1.x.avi", "video.avi"),
            ("what?.webm", "video.webm"),
            (&format!("{}.mp4", "a".repeat(300)), "video.mp4"),
        ] {
            assert_eq!(usable(name), used);
        }
    }
}
