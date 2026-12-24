//! One file that holds a project and its video: what is written, and when.

use std::cell::Cell;
use std::fs::{self, File, FileTimes};
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use tracker_core::project::{
    Bundle, BundleError, Clip, Project, ProjectError, TrackedObject, is_bundle, save_bundle,
};
use zip::{CompressionMethod, ZipArchive};

/// A folder of its own for each test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bundle-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let name = |entry: std::io::Result<fs::DirEntry>| entry.unwrap().file_name();
        let mut names: Vec<_> = entries.map(|e| name(e).into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn project(video: &str) -> Project {
    let clip = Clip {
        name: video.into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    };
    Project {
        objects: vec![TrackedObject::new("Ball")],
        ..Project::new(clip)
    }
}

/// Bytes that do not repeat, so that any mix-up shows.
fn pictures(length: usize) -> Vec<u8> {
    let next = |seed: &mut u32| {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Some((*seed >> 24) as u8)
    };
    std::iter::repeat(())
        .scan(7, |seed, ()| next(seed))
        .take(length)
        .collect()
}

const GO_ON: &dyn Fn(u64) -> bool = &|_| true;

#[test]
fn the_project_and_every_byte_of_the_video_come_back() {
    let folder = Folder::new("whole");
    let film = pictures(3 << 20);
    let video = folder.put("throw.mp4", &film);
    let to = folder.0.join("throw.motion");
    let told = Cell::new(0);
    let watch = |done| {
        assert!(done >= told.replace(done));
        true
    };
    save_bundle(&project("throw.mp4"), &video, &to, &watch).unwrap();
    assert_eq!(told.get(), film.len() as u64);
    assert_eq!(folder.names(), ["throw.motion", "throw.mp4"]);
    assert_eq!(fs::read(&video).unwrap(), film);

    assert!(is_bundle(&to).unwrap());
    let mut bundle = Bundle::open(&to).unwrap();
    assert_eq!(bundle.project(), &project("throw.mp4"));
    assert_eq!(bundle.video_size().unwrap(), film.len() as u64);
    let mut copied = Vec::new();
    bundle.copy_video(&mut copied, GO_ON).unwrap();
    assert!(copied == film);
}

/// So that nobody needs this program to get at what is theirs.
#[test]
fn anything_that_unzips_gives_the_project_with_its_video_beside_it() {
    let folder = Folder::new("unzip");
    let video = folder.put("Ball 1 é.MP4", b"pictures");
    let to = folder.0.join("x.motion");
    save_bundle(&project("Ball 1 é.MP4"), &video, &to, GO_ON).unwrap();
    let mut zip = ZipArchive::new(File::open(&to).unwrap()).unwrap();
    let out = folder.0.join("out");
    fs::create_dir(&out).unwrap();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        assert_eq!(file.compression(), CompressionMethod::Stored);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        fs::write(out.join(&*file.name().unwrap()), bytes).unwrap();
    }
    let project = Project::open(&out.join("project.json")).unwrap();
    let beside = project.video_beside(&out.join("project.json")).unwrap();
    assert_eq!(fs::read(beside).unwrap(), b"pictures");
}

/// Some names cannot be used on every system, and one belongs to the project.
#[test]
fn a_video_with_a_name_that_could_do_harm_is_stored_under_a_plain_one() {
    let folder = Folder::new("names");
    let video = folder.put("v", b"pictures");
    let to = folder.0.join("x.motion");
    for name in [
        "..",
        "../a.mp4",
        "/etc/a.mp4",
        "C:\\a.mp4",
        "a:b.mp4",
        "NUL.mp4",
        "Project.JSON",
        "a.mp4 ",
        "a.",
        "throw.exe",
        "throw.mp4.lnk",
        "throw",
        "mp4",
    ] {
        save_bundle(&project(name), &video, &to, GO_ON).unwrap();
        let zip = ZipArchive::new(File::open(&to).unwrap()).unwrap();
        let names = zip.file_names().map(|name| name.unwrap().into_owned());
        let mut stored: Vec<String> = names.collect();
        stored.sort_unstable();
        assert_eq!(stored, ["project.json", "video"], "{name}");
        // The project keeps its own name for it.
        let bundle = Bundle::open(&to).unwrap();
        assert_eq!(bundle.project().clip.name, name);
    }
    for name in ["throw.mp4", "Throw 2.exe.MOV"] {
        save_bundle(&project(name), &video, &to, GO_ON).unwrap();
        let zip = ZipArchive::new(File::open(&to).unwrap()).unwrap();
        assert!(zip.file_names().any(|stored| stored.unwrap() == name));
    }
}

#[test]
fn stopping_at_any_moment_leaves_what_was_there() {
    let folder = Folder::new("stop");
    let film = pictures(2 << 20);
    let video = folder.put("v.mp4", &film);
    let to = folder.0.join("x.motion");
    let project = project("v.mp4");
    let asked = Cell::new(0);
    let count = |_| {
        asked.set(asked.get() + 1);
        true
    };
    save_bundle(&project, &video, &folder.0.join("all.motion"), &count).unwrap();
    let times = asked.get();
    assert!(times > 4, "asked only {times} times");
    fs::remove_file(folder.0.join("all.motion")).unwrap();

    for old in [None, Some("somebody's work")] {
        if let Some(old) = old {
            fs::write(&to, old).unwrap();
        }
        // The last one is when everything has been written.
        for stop in [1, times / 2, times] {
            asked.set(0);
            let watch = |_| {
                asked.set(asked.get() + 1);
                asked.get() < stop
            };
            let why = save_bundle(&project, &video, &to, &watch).unwrap_err();
            assert!(matches!(why, BundleError::Stopped), "{why:?}");
            assert_eq!(asked.get(), stop, "it went on after it was stopped");
            let left = fs::read_to_string(&to).ok();
            assert_eq!(left.as_deref(), old);
            assert_eq!(folder.names().len(), 1 + usize::from(old.is_some()));
        }
    }
}

#[test]
fn unpacking_stops_when_asked() {
    let folder = Folder::new("stop-unpacking");
    let video = folder.put("v.mp4", &pictures(1 << 20));
    let to = folder.0.join("x.motion");
    save_bundle(&project("v.mp4"), &video, &to, GO_ON).unwrap();
    let mut copied = Vec::new();
    let watch = |done| done < 300_000;
    let stopped = Bundle::open(&to).unwrap().copy_video(&mut copied, &watch);
    assert!(matches!(stopped, Err(BundleError::Stopped)));
    assert!((300_000..500_000).contains(&copied.len()));
}

#[test]
fn nothing_is_written_without_a_video_or_a_sound_project() {
    let folder = Folder::new("nothing");
    let to = folder.0.join("x.motion");
    let gone = save_bundle(&project("v.mp4"), &folder.0.join("v.mp4"), &to, GO_ON);
    assert!(matches!(gone, Err(BundleError::NoVideo(_))));
    let video = folder.put("v.mp4", b"pictures");
    let mut unsound = project("v.mp4");
    unsound.filmed_at = Some(f64::NAN);
    let refused = save_bundle(&unsound, &video, &to, GO_ON);
    assert!(matches!(
        refused,
        Err(BundleError::Project(ProjectError::Unsound(_)))
    ));
    assert_eq!(folder.names(), ["v.mp4"]);
}

/// A file with a hole in it takes no room.
#[cfg(unix)]
#[test]
fn a_video_that_could_not_be_opened_again_is_not_saved() {
    let folder = Folder::new("large");
    let video = folder.put("v.mp4", b"");
    let file = File::options().write(true).open(&video).unwrap();
    file.set_len(8 << 30).unwrap();
    let to = folder.0.join("x.motion");
    let refused = save_bundle(&project("v.mp4"), &video, &to, GO_ON);
    assert!(matches!(refused, Err(BundleError::TooLarge)));
    assert_eq!(folder.names(), ["v.mp4"]);
}

#[test]
fn saving_again_replaces_the_older_file() {
    let folder = Folder::new("again");
    let video = folder.put("v.mp4", b"pictures");
    let to = folder.0.join("x.motion");
    save_bundle(&project("v.mp4"), &video, &to, GO_ON).unwrap();
    let mut newer = project("v.mp4");
    newer.objects.push(TrackedObject::new("Trolley"));
    save_bundle(&newer, &video, &to, GO_ON).unwrap();
    assert_eq!(Bundle::open(&to).unwrap().project(), &newer);
}

#[test]
fn what_a_crash_left_is_cleared_but_nothing_else() {
    let folder = Folder::new("crash");
    let video = folder.put("v.mp4", b"pictures");
    let ours = "tracker-0123456789abcdef.part";
    let kept = [
        "tracker-0123456789abcde.part",
        "tracker-0123456789abcdeg.part",
        "tracker-notes.part",
        "x.part",
    ];
    // Perhaps still being written by another window.
    folder.put("tracker-00000000000000aa.part", b"half");
    let long_ago = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
    for name in kept.into_iter().chain([ours]) {
        let path = folder.put(name, b"half");
        let file = File::options().write(true).open(path).unwrap();
        file.set_times(FileTimes::new().set_modified(long_ago))
            .unwrap();
    }
    save_bundle(&project("v.mp4"), &video, &folder.0.join("x.motion"), GO_ON).unwrap();
    let names = folder.names();
    assert!(!names.iter().any(|name| name == ours), "{names:?}");
    assert_eq!(names.len(), kept.len() + 3, "{names:?}");
}

#[test]
fn an_ordinary_project_is_not_taken_for_one_with_its_video() {
    let folder = Folder::new("kinds");
    let path = folder.0.join("x.motion");
    project("v.mp4").save(&path).unwrap();
    assert!(!is_bundle(&path).unwrap());
    fs::write(&path, b"PK").unwrap();
    assert!(!is_bundle(&path).unwrap());
    assert!(is_bundle(&folder.0.join("missing")).is_err());
}
