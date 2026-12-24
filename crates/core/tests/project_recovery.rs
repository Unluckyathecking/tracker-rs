//! Work that was never saved, after a crash and after a normal close.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tracker_core::geom::Point;
use tracker_core::project::{
    Clip, Mark, Project, ProjectError, Recoverable, TrackedObject, WorkingCopy, recoverable,
};

/// A folder that is not there yet, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("recovery-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Self(path.join("data").join("recovery"))
    }

    /// Everything inside, however deep.
    fn contents(&self) -> Vec<PathBuf> {
        fn all(folder: &Path, found: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    all(&path, found);
                }
                found.push(path);
            }
        }
        let mut found = Vec::new();
        all(&self.0, &mut found);
        found
    }

    /// The only copy there is.
    fn copy(&self) -> PathBuf {
        let mut copies = self.contents();
        copies.retain(|path| path.extension().is_some_and(|e| e == "json"));
        assert_eq!(copies.len(), 1, "{copies:?}");
        copies.remove(0)
    }

    /// The lock that belongs to it.
    fn lock(&self) -> PathBuf {
        self.copy().parent().unwrap().with_extension("lock")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap().parent().unwrap());
    }
}

fn work(video: &str, marks: usize) -> Project {
    let clip = Clip {
        name: video.into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    };
    let mut project = Project {
        objects: vec![TrackedObject::new("Ball")],
        ..Project::new(clip)
    };
    for k in 0..marks {
        let place = Point::new(100.0 + k as f64 / 3.0, 200.0);
        project.put(0, k, Mark::by_hand(k as f64 / 30.0, place, 14.0));
    }
    project
}

/// What a program that stops without warning leaves behind.
fn crash(folder: &Folder, project: &Project) {
    let mut window = WorkingCopy::new(&folder.0).unwrap();
    window.keep(project).unwrap();
}

/// The copies, where every one can be looked at.
fn copies(folder: &Folder) -> Vec<Recoverable> {
    let found = recoverable(&folder.0).unwrap();
    assert!(found.out_of_reach.is_empty(), "{:?}", found.out_of_reach);
    found.copies
}

fn videos(folder: &Folder) -> Vec<String> {
    let found = copies(folder);
    let name = |project: Result<Project, ProjectError>| project.unwrap().clip.name;
    found.into_iter().map(|one| name(one.project)).collect()
}

#[test]
fn there_is_nothing_to_recover_at_first() {
    let folder = Folder::new("first");
    assert!(copies(&folder).is_empty());
    assert!(!folder.0.exists());
    WorkingCopy::new(&folder.0).unwrap();
    assert!(copies(&folder).is_empty());
    assert!(folder.contents().is_empty());
}

#[test]
fn work_never_saved_comes_back_after_a_crash() {
    let folder = Folder::new("crash");
    let before = SystemTime::now() - Duration::from_secs(5);
    let mut window = WorkingCopy::new(&folder.0).unwrap();
    for marks in 0..4 {
        window.keep(&work("throw.mp4", marks)).unwrap();
    }
    drop(window);
    let mut found = copies(&folder);
    assert_eq!(found.len(), 1);
    let one = found.remove(0);
    assert_eq!(one.project.as_ref().unwrap().clip.name, "throw.mp4");
    assert!(one.time > before && one.time < before + Duration::from_secs(60));
    let (project, _) = one.open().unwrap();
    assert_eq!(project, work("throw.mp4", 3));
}

#[test]
fn a_panic_does_not_count_as_a_normal_close() {
    let folder = Folder::new("panic");
    let place = folder.0.clone();
    let failed = std::thread::spawn(move || {
        let mut window = WorkingCopy::new(&place).unwrap();
        window.keep(&work("throw.mp4", 1)).unwrap();
        panic!("as if something had gone wrong in the window");
    });
    assert!(failed.join().is_err());
    assert_eq!(videos(&folder), ["throw.mp4"]);
}

#[test]
fn a_normal_close_leaves_nothing_behind() {
    let folder = Folder::new("close");
    let mut window = WorkingCopy::new(&folder.0).unwrap();
    window.keep(&work("throw.mp4", 1)).unwrap();
    window.discard().unwrap();
    assert!(folder.contents().is_empty(), "{:?}", folder.contents());
}

#[test]
fn saved_work_is_offered_again_only_once_it_has_changed() {
    let folder = Folder::new("saved");
    let mut window = WorkingCopy::new(&folder.0).unwrap();
    let project = work("throw.mp4", 1);
    window.keep(&project).unwrap();
    window.saved(&project, &project).unwrap();
    window.keep(&project).unwrap();
    drop(window);
    assert!(videos(&folder).is_empty());
    assert!(folder.contents().is_empty());

    let mut window = WorkingCopy::new(&folder.0).unwrap();
    window.saved(&project, &project).unwrap();
    window.keep(&work("throw.mp4", 2)).unwrap();
    drop(window);
    assert_eq!(videos(&folder), ["throw.mp4"]);
}

#[test]
fn work_done_during_a_save_is_still_kept_after_it() {
    let folder = Folder::new("meanwhile");
    let [before, after] = [1, 2].map(|marks| work("throw.mp4", marks));
    // The window got to keep it while the save was running, or it did not.
    for kept in [true, false] {
        let mut window = WorkingCopy::new(&folder.0).unwrap();
        window.keep(&before).unwrap();
        if kept {
            window.keep(&after).unwrap();
        }
        window.saved(&before, &after).unwrap();
        drop(window);
        let one = copies(&folder).remove(0);
        assert_eq!(*one.project.as_ref().unwrap(), after);
        one.discard().unwrap();
    }
}

#[test]
fn going_back_to_an_earlier_save_during_a_save_is_kept_too() {
    let folder = Folder::new("back");
    let [first, second] = [1, 2].map(|marks| work("throw.mp4", marks));
    let mut window = WorkingCopy::new(&folder.0).unwrap();
    window.saved(&first, &first).unwrap();
    window.saved(&second, &first).unwrap();
    drop(window);
    let one = copies(&folder).remove(0);
    assert_eq!(one.project.unwrap(), first);
}

#[test]
fn work_that_has_not_changed_is_not_written_again() {
    let folder = Folder::new("unchanged");
    let mut window = WorkingCopy::new(&folder.0).unwrap();
    window.keep(&work("throw.mp4", 1)).unwrap();
    fs::write(folder.copy(), "touched").unwrap();
    window.keep(&work("throw.mp4", 1)).unwrap();
    assert_eq!(fs::read(folder.copy()).unwrap(), b"touched");
    window.keep(&work("throw.mp4", 2)).unwrap();
    assert_eq!(Project::open(&folder.copy()).unwrap(), work("throw.mp4", 2));
}

#[test]
fn open_windows_keep_out_of_each_others_way() {
    let folder = Folder::new("windows");
    crash(&folder, &work("lost.mp4", 1));
    let mut first = WorkingCopy::new(&folder.0).unwrap();
    first.keep(&work("first.mp4", 1)).unwrap();
    let mut second = WorkingCopy::new(&folder.0).unwrap();
    // One without any work yet has to survive the tidying too.
    assert_eq!(videos(&folder), ["lost.mp4"]);
    second.keep(&work("second.mp4", 1)).unwrap();
    first.keep(&work("first.mp4", 2)).unwrap();
    assert_eq!(videos(&folder), ["lost.mp4"]);
    // While one window asks about a copy, the other is not offered it.
    let offered = copies(&folder);
    assert!(videos(&folder).is_empty());
    let (_, taken) = offered.into_iter().next().unwrap().open().unwrap();
    assert!(videos(&folder).is_empty());
    taken.discard().unwrap();
    first.discard().unwrap();
    drop(second);
    assert_eq!(videos(&folder), ["second.mp4"]);
}

#[test]
fn many_windows_can_start_and_stop_at_once() {
    let folder = Folder::new("many");
    std::thread::scope(|threads| {
        for window in 0..8 {
            let folder = &folder;
            threads.spawn(move || {
                for turn in 0..20 {
                    let name = format!("{window}-{turn}.mp4");
                    let mut copy = WorkingCopy::new(&folder.0).unwrap();
                    assert!(copies(folder).is_empty());
                    copy.keep(&work(&name, 1)).unwrap();
                    copy.keep(&work(&name, 2)).unwrap();
                    copy.discard().unwrap();
                }
            });
        }
    });
    assert!(copies(&folder).is_empty());
    assert!(folder.contents().is_empty(), "{:?}", folder.contents());
}

#[test]
fn recovered_work_survives_a_second_crash_and_can_be_discarded() {
    let folder = Folder::new("again");
    crash(&folder, &work("throw.mp4", 2));
    // Neither looking nor opening uses the copy up.
    assert_eq!(videos(&folder), ["throw.mp4"]);
    let one = copies(&folder).remove(0);
    let (_, mut window) = one.open().unwrap();
    window.keep(&work("throw.mp4", 3)).unwrap();
    drop(window);
    let one = copies(&folder).remove(0);
    assert_eq!(*one.project.as_ref().unwrap(), work("throw.mp4", 3));
    one.discard().unwrap();
    assert!(folder.contents().is_empty());
}

#[test]
fn the_latest_work_comes_first() {
    let folder = Folder::new("order");
    for (name, age) in [("b.mp4", 60), ("c.mp4", 0), ("a.mp4", 3600)] {
        let mut window = WorkingCopy::new(&folder.0).unwrap();
        window.keep(&work(name, 1)).unwrap();
        let written = SystemTime::now() - Duration::from_secs(age);
        let copy = folder.contents().into_iter().find(|path| {
            path.extension().is_some_and(|e| e == "json")
                && Project::open(path).unwrap().clip.name == name
        });
        let file = fs::OpenOptions::new().write(true).open(copy.unwrap());
        file.unwrap().set_modified(written).unwrap();
    }
    assert_eq!(videos(&folder), ["c.mp4", "b.mp4", "a.mp4"]);
}

#[test]
fn a_damaged_copy_does_not_hide_the_others() {
    let folder = Folder::new("damaged");
    let whole = work("throw.mp4", 1).to_bytes().unwrap();
    let mut impossible: serde_json::Value = serde_json::from_slice(&whole).unwrap();
    impossible["clip"]["width"] = 0.into();
    let impossible = impossible.to_string().into_bytes();
    for bytes in [&b""[..], &whole[..100], &[0; 4096], &impossible] {
        crash(&folder, &work("bad.mp4", 1));
        fs::write(folder.copy(), bytes).unwrap();
        crash(&folder, &work("good.mp4", 1));
        let found = copies(&folder);
        let (good, bad): (Vec<_>, Vec<_>) = found.into_iter().partition(|c| c.project.is_ok());
        assert_eq!((good.len(), bad.len()), (1, 1));
        assert!(matches!(bad[0].project, Err(ProjectError::Damaged(_))));
        for one in good.into_iter().chain(bad) {
            one.discard().unwrap();
        }
        assert!(folder.contents().is_empty());
    }
}

#[test]
fn work_is_not_lost_with_its_lock() {
    let folder = Folder::new("unlocked");
    crash(&folder, &work("throw.mp4", 1));
    fs::remove_file(folder.lock()).unwrap();
    assert_eq!(videos(&folder), ["throw.mp4"]);
}

#[test]
fn a_copy_that_cannot_be_looked_at_is_reported_and_left_alone() {
    let folder = Folder::new("reach");
    // One with nothing in it is no loss.
    drop(WorkingCopy::new(&folder.0).unwrap());
    let empty = folder.contents().into_iter().find(|path| path.is_file());
    crash(&folder, &work("lost.mp4", 1));
    let lock = folder.lock();
    let before = fs::metadata(&lock).unwrap().permissions();
    let mut fixed = before.clone();
    fixed.set_readonly(true);
    for lock in [&empty.unwrap(), &lock] {
        fs::set_permissions(lock, fixed.clone()).unwrap();
    }
    crash(&folder, &work("good.mp4", 1));
    let found = recoverable(&folder.0).unwrap();
    assert_eq!(found.copies.len(), 1);
    assert_eq!(found.out_of_reach.len(), 1, "{:?}", found.out_of_reach);
    drop(found);
    fs::set_permissions(&lock, before).unwrap();
    let mut names = videos(&folder);
    names.sort();
    assert_eq!(names, ["good.mp4", "lost.mp4"]);
}

#[test]
fn something_else_in_the_place_of_a_copy_is_reported() {
    let folder = Folder::new("other");
    crash(&folder, &work("throw.mp4", 1));
    let copy = folder.copy();
    fs::remove_file(&copy).unwrap();
    fs::create_dir(&copy).unwrap();
    let found = recoverable(&folder.0).unwrap();
    assert_eq!((found.copies.len(), found.out_of_reach.len()), (0, 1));
    assert!(copy.is_dir());
}

#[cfg(unix)]
#[test]
fn a_folder_that_belongs_to_someone_else_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("owner");
    crash(&folder, &work("throw.mp4", 1));
    let place = folder.copy().parent().unwrap().to_owned();
    // As good as someone else's: nothing in it can be reached.
    fs::set_permissions(&place, fs::Permissions::from_mode(0o000)).unwrap();
    let found = recoverable(&folder.0).unwrap();
    fs::set_permissions(&place, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!((found.copies.len(), found.out_of_reach.len()), (0, 1));
    assert_eq!(videos(&folder), ["throw.mp4"]);
}

#[test]
fn a_copy_from_a_newer_program_says_so_and_stays() {
    let folder = Folder::new("newer");
    crash(&folder, &work("throw.mp4", 1));
    let bytes = fs::read(folder.copy()).unwrap();
    let mut newer: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    newer["version"] = 1000.into();
    fs::write(folder.copy(), newer.to_string()).unwrap();
    let one = copies(&folder).remove(0);
    assert!(matches!(one.project, Err(ProjectError::Newer)));
    assert!(matches!(one.open(), Err(ProjectError::Newer)));
    assert_eq!(copies(&folder).len(), 1);
}

#[test]
fn half_written_files_are_tidied_and_other_things_left_alone() {
    let folder = Folder::new("tidy");
    // A crash while the very first copy was being written.
    drop(WorkingCopy::new(&folder.0).unwrap());
    let place = folder.contents().into_iter().find(|p| p.is_dir()).unwrap();
    fs::write(place.join("tracker-1.part"), "half").unwrap();
    // A crash before there was even a folder, and one while it was removed.
    fs::write(folder.0.join("0123456789abcdef.lock"), "").unwrap();
    fs::create_dir(folder.0.join("123456789abcdef0")).unwrap();
    // Not made here.
    fs::create_dir(folder.0.join("photos")).unwrap();
    fs::write(folder.0.join("photos").join("lock"), "").unwrap();
    fs::write(folder.0.join("notes.txt"), "mine").unwrap();
    assert!(copies(&folder).is_empty());
    let mut left = folder.contents();
    left.sort();
    let expected = ["notes.txt", "photos", "photos/lock"].map(|name| folder.0.join(name));
    assert_eq!(left, expected);
}

#[test]
fn a_copy_that_cannot_be_written_leaves_the_one_before() {
    let folder = Folder::new("refused");
    let mut window = WorkingCopy::new(&folder.0).unwrap();
    window.keep(&work("throw.mp4", 1)).unwrap();
    let mut impossible = work("throw.mp4", 2);
    impossible.time_origin = Some(f64::NAN);
    // Every time, and not only the first.
    for _ in 0..2 {
        let refused = window.keep(&impossible);
        assert!(matches!(refused, Err(ProjectError::Unsound(_))));
    }
    drop(window);
    let found = copies(&folder).remove(0);
    assert_eq!(found.project.unwrap(), work("throw.mp4", 1));
}

#[cfg(unix)]
#[test]
fn nobody_else_can_look_at_the_copies() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("private");
    crash(&folder, &work("throw.mp4", 1));
    for path in [folder.0.clone(), folder.copy().parent().unwrap().into()] {
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{path:?}");
    }
}
