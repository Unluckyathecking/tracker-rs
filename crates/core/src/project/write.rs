//! Writing a file so that it is either whole or not there.

use std::collections::hash_map::RandomState;
use std::fs::{self, DirEntry, File, Metadata, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Replace a file in one go, so that a failure part way leaves the old one.
///
/// The new file has the permissions of the old one, and an old one that is marked
/// read-only is not replaced. If `path` is a link, the new file takes the place of
/// the link. What it led to stays as it was, because nobody chose to change that.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(path, |file| file.write_all(bytes))
}

pub(super) fn replace(
    path: &Path,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let old = match fs::symlink_metadata(path) {
        Err(why) if why.kind() == ErrorKind::NotFound => None,
        // The permissions of a link say nothing.
        found => Some(found?).filter(Metadata::is_file),
    };
    if old.as_ref().is_some_and(|old| old.permissions().readonly()) {
        let why = "The file that is there already is marked read-only.";
        return Err(io::Error::new(ErrorKind::PermissionDenied, why));
    }
    let (file, part) = create_beside(path, names(), old.as_ref())?;
    finish(file, old.as_ref(), fill)
        .and_then(|()| fs::rename(&part, path))
        .inspect_err(|_| {
            // The first error is the one worth telling.
            let _ = fs::remove_file(&part);
        })
}

/// Fill a file and close it. An open one cannot always be moved or removed.
fn finish(
    mut file: File,
    old: Option<&Metadata>,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    keep_permissions(&file, old)?;
    fill(&mut file)?;
    flush(&file)
}

/// Names that nobody can have prepared for. They do not grow with the name of the
/// file, which may already be as long as a name can be.
fn names() -> impl Iterator<Item = String> {
    const TRIES: usize = 100;
    let any = || RandomState::new().build_hasher().finish();
    std::iter::repeat_with(move || format!("tracker-{:016x}.part", any())).take(TRIES)
}

/// Remove what a crash left beside `path` while something was being written there. A
/// file that changed in the last day may still be in use by another window.
pub(super) fn clear_old_parts(path: &Path) {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    // A path without a folder means the current one.
    let folder = path.with_file_name(".");
    let is_old = |entry: &DirEntry| {
        let found = entry.metadata().ok().filter(Metadata::is_file);
        let age = found.and_then(|found| found.modified().ok()?.elapsed().ok());
        age.is_some_and(|age| age > DAY)
    };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(is_part) && is_old(&entry) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Whether a file has one of our [`names`].
fn is_part(name: &str) -> bool {
    let number = name
        .strip_prefix("tracker-")
        .and_then(|rest| rest.strip_suffix(".part"));
    number.is_some_and(|n| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Make a file in the same folder as `path`, under the first name that is free. A
/// link counts as taken, wherever it leads.
fn create_beside(
    path: &Path,
    names: impl Iterator<Item = String>,
    old: Option<&Metadata>,
) -> io::Result<(File, PathBuf)> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    if let Some(old) = old {
        // Nobody may open it who could not open the old one, even for a moment.
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        options.mode(old.mode() & 0o777);
    }
    #[cfg(not(unix))]
    let _ = old;
    let mut taken = ErrorKind::AlreadyExists.into();
    for name in names {
        let part = path.with_file_name(name);
        match options.open(&part) {
            Err(why) if why.kind() == ErrorKind::AlreadyExists => taken = why,
            file => return Ok((file?, part)),
        }
    }
    Err(taken)
}

/// Elsewhere than on Unix, the folder decides who may open a file.
fn keep_permissions(file: &File, old: Option<&Metadata>) -> io::Result<()> {
    let old = old.filter(|_| cfg!(unix)).map(Metadata::permissions);
    let Some(old) = old else { return Ok(()) };
    // Some shared folders give every file the same ones, and refuse to set any.
    if file.metadata()?.permissions() == old {
        return Ok(());
    }
    file.set_permissions(old)
}

/// Wait until the bytes are on the disk. Otherwise the new name could be there
/// before them, and a power cut would leave an empty file in place of the old one.
pub(super) fn flush(file: &File) -> io::Result<()> {
    match file.sync_all() {
        Err(why) if is_not_offered(&why) => Ok(()),
        done => done,
    }
}

/// Whether a disk cannot be told to flush at all, as some shared folders cannot.
/// A full disk or a broken one is another matter.
fn is_not_offered(why: &io::Error) -> bool {
    /// "Inappropriate ioctl" and "Operation not supported" on a Mac.
    const MAC: [i32; 2] = [25, 45];
    matches!(why.kind(), ErrorKind::Unsupported | ErrorKind::InvalidInput)
        || cfg!(target_vendor = "apple") && why.raw_os_error().is_some_and(|n| MAC.contains(&n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, removed afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("write-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        /// Make a file, or change it.
        fn put(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, text).unwrap();
            path
        }

        fn text(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap()
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).unwrap();
            let name = |entry: io::Result<fs::DirEntry>| entry.unwrap().file_name();
            let mut names: Vec<String> = entries
                .map(|entry| name(entry).into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        fn link(&self, name: &str, to: &Path) -> PathBuf {
            #[cfg(unix)]
            use std::os::unix::fs::symlink;
            #[cfg(windows)]
            use std::os::windows::fs::symlink_file as symlink;
            let path = self.0.join(name);
            symlink(to, &path).expect("Windows allows links in its Developer Mode");
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_file_is_made_and_then_replaced() {
        let folder = Folder::new("replace");
        let path = folder.0.join("x.json");
        for text in ["a long first version", "short"] {
            write_whole(&path, text.as_bytes()).unwrap();
            assert_eq!(folder.text("x.json"), text);
            assert_eq!(folder.names(), ["x.json"]);
        }
    }

    #[test]
    fn a_file_named_like_an_unfinished_one_is_left_alone() {
        let folder = Folder::new("part");
        let path = folder.put("x.json", "old");
        folder.put("x.json.part", "mine");
        folder.put("x.part", "mine too");
        write_whole(&path, b"new").unwrap();
        assert_eq!(folder.text("x.json"), "new");
        assert_eq!(folder.text("x.json.part"), "mine");
        assert_eq!(folder.text("x.part"), "mine too");
        assert_eq!(folder.names(), ["x.json", "x.json.part", "x.part"]);
    }

    #[test]
    fn a_link_beside_the_file_is_not_followed() {
        let (folder, away) = (Folder::new("beside"), Folder::new("beside-away"));
        let essay = away.put("essay.txt", "essay");
        folder.link("x.json.part", &essay);
        write_whole(&folder.0.join("x.json"), b"new").unwrap();
        assert_eq!(folder.text("x.json"), "new");
        assert_eq!(away.text("essay.txt"), "essay");
    }

    #[test]
    fn a_name_that_is_taken_is_passed_over() {
        let (folder, away) = (Folder::new("taken"), Folder::new("taken-away"));
        folder.put("1", "mine");
        folder.link("2", &away.put("essay.txt", "essay"));
        folder.link("3", &away.0.join("nothing"));
        let path = folder.0.join("x.json");
        let names = |last: u32| (1..=last).map(|n| n.to_string());
        let (mut file, part) = create_beside(&path, names(4), None).unwrap();
        file.write_all(b"new").unwrap();
        assert_eq!(part, folder.0.join("4"));
        assert_eq!(folder.text("1"), "mine");
        assert_eq!(away.text("essay.txt"), "essay");
        assert_eq!(away.names(), ["essay.txt"]);
        let none = create_beside(&path, names(4), None).unwrap_err();
        assert_eq!(none.kind(), ErrorKind::AlreadyExists);
    }

    #[test]
    fn no_two_unfinished_files_share_a_name() {
        let (a, b): (Vec<_>, Vec<_>) = (names().collect(), names().collect());
        assert!(a.iter().all(|name| !b.contains(name)));
        assert!(a.iter().all(|name| is_part(name)));
        assert_ne!(a[0], a[1]);
    }

    #[test]
    fn a_failed_write_leaves_the_old_file_and_nothing_else() {
        let folder = Folder::new("full");
        let path = folder.0.join("x.json");
        let fail = || {
            let full = replace(&path, |file| {
                file.write_all(b"half")?;
                Err(ErrorKind::StorageFull.into())
            });
            assert_eq!(full.unwrap_err().kind(), ErrorKind::StorageFull);
        };
        fail();
        assert!(folder.names().is_empty(), "{:?}", folder.names());
        folder.put("x.json", "old");
        fail();
        assert_eq!(folder.text("x.json"), "old");
        assert_eq!(folder.names(), ["x.json"]);
    }

    #[test]
    fn a_failed_move_leaves_nothing_behind() {
        let folder = Folder::new("move");
        let path = folder.0.join("x.json");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside"), "kept").unwrap();
        assert!(write_whole(&path, b"new").is_err());
        assert_eq!(fs::read(path.join("inside")).unwrap(), b"kept");
        assert_eq!(folder.names(), ["x.json"]);
        assert!(write_whole(&folder.0.join("missing").join("x.json"), b"new").is_err());
        assert_eq!(folder.names(), ["x.json"]);
    }

    #[test]
    fn a_file_takes_the_place_of_a_link() {
        let (folder, away) = (Folder::new("link"), Folder::new("link-away"));
        let path = folder.link("x.json", &away.put("essay.txt", "essay"));
        write_whole(&path, b"new").unwrap();
        assert!(fs::symlink_metadata(&path).unwrap().is_file());
        assert_eq!(folder.text("x.json"), "new");
        assert_eq!(away.text("essay.txt"), "essay");
        assert_eq!(
            (folder.names(), away.names().len()),
            (vec!["x.json".into()], 1)
        );
    }

    #[test]
    fn a_file_marked_read_only_is_not_replaced() {
        let folder = Folder::new("read-only");
        let path = folder.put("x.json", "old");
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        let refused = write_whole(&path, b"new").unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::PermissionDenied);
        assert_eq!(folder.text("x.json"), "old");
        assert_eq!(folder.names(), ["x.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn permissions_are_the_usual_ones_or_those_of_the_old_file() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("permissions");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o7777;
        let usual = mode(&folder.put("usual", ""));
        let path = folder.0.join("x.json");
        write_whole(&path, b"new").unwrap();
        assert_eq!(mode(&path), usual);
        // Private, shared with a group, and open to all.
        for kept in [0o600, 0o660, 0o666] {
            fs::set_permissions(&path, fs::Permissions::from_mode(kept)).unwrap();
            write_whole(&path, b"newer").unwrap();
            assert_eq!(mode(&path), kept, "{kept:o}");
        }
        // A link would allow everything.
        let link = folder.link("link", &path);
        write_whole(&link, b"new").unwrap();
        assert_eq!(mode(&link), usual);
    }

    #[test]
    fn only_a_disk_that_cannot_flush_is_excused() {
        for kind in [
            ErrorKind::StorageFull,
            ErrorKind::QuotaExceeded,
            ErrorKind::PermissionDenied,
            ErrorKind::Other,
        ] {
            assert!(!is_not_offered(&kind.into()), "{kind}");
        }
        assert!(is_not_offered(&ErrorKind::Unsupported.into()));
        // An unreadable disk on Unix, and no permission on Windows.
        assert!(!is_not_offered(&io::Error::from_raw_os_error(5)));
    }
}
