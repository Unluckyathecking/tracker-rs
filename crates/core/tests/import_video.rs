//! The videos of projects from Tracker, as real files.

#[allow(dead_code, reason = "the videos here are real")]
mod trk;

use std::cell::Cell;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use tracker_core::image::Yuv;
use tracker_core::import::{self, FORMATS, Foreign, Imported};
use tracker_core::project::Clip;
use tracker_core::video::{Codec, Video, encode};
use trk::{FRAMES, SAVED, TRK, changed};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// Removed in the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("import-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn film(folder: &Path, rate: f64) -> PathBuf {
    let path = folder.join("filmed.mp4");
    let grey = |n: usize| Yuv::new(640, 480, vec![(4 * n) as u8; 640 * 480 * 3 / 2]).unwrap();
    let codec = Codec::Mpeg4 { quality: 3 };
    encode(&path, rate, codec, None, (0..FRAMES).map(grey)).unwrap();
    path
}

/// As Tracker writes it, with the video in the folder `videos`.
fn trz(trk: &str, video: &[u8]) -> Box<dyn Foreign> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [("throw.trk", trk.as_bytes()), ("videos/throw.mp4", video)] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    import::open(Cursor::new(zip.finish().unwrap().into_inner())).unwrap()
}

/// The time and place of each point of the first object, and what was told.
fn through_an_mp4(name: &str, trk: &str, rate: f64) -> (Vec<[f64; 3]>, Imported) {
    let folder = Folder::new(name);
    let film = film(folder.path(), rate);
    let mut opened = trz(trk, &fs::read(&film).unwrap());
    assert_eq!(opened.packed_video(), Some("throw.mp4"));
    let to = folder.path().join("throw.mp4");
    import::unpack(&mut *opened, &to, &|| true).unwrap();
    assert_eq!(fs::read(&to).unwrap(), fs::read(&film).unwrap());
    let video = Video::open(&to).unwrap();
    let imported = opened.project(&video).unwrap();
    let project = &imported.project;
    assert_eq!(project.clip, Clip::of(&video));
    assert_eq!(project.clip.frames, FRAMES);
    let rows = project.analyse(&project.objects[0]).unwrap().rows;
    let shown = rows.iter().map(|row| {
        let place = row.state.position;
        [row.state.time, place.x.value, place.y.value]
    });
    (shown.collect(), imported)
}

fn is_near(shown: &[[f64; 3]], wanted: &[[f64; 3]]) -> bool {
    let pairs = shown.iter().flatten().zip(wanted.iter().flatten());
    shown.len() == wanted.len() && pairs.into_iter().all(|(a, b)| (a - b).abs() < 1e-4)
}

#[test]
fn a_project_with_an_mp4_gives_the_numbers_of_the_file() {
    for (rate, frame) in [
        (30.0, "33.333333333333336"),
        (30000.0 / 1001.0, "33.36666666666667"),
        (240.0, "4.166666666666667"),
    ] {
        let trk = TRK.replace("33.333333333333336", frame);
        let (shown, imported) = through_an_mp4("rate", &trk, rate);
        // Its time starts at 0.5 s in frame 10, and the next point is two frames on.
        let wanted = [[0.5, 1.0, 2.0], [0.5 + 2.0 / rate, 1.1, 2.195]];
        assert!(is_near(&shown, &wanted), "{rate}: {shown:?}");
        let is_rate = |line: &String| line.starts_with("The frame rate");
        assert!(imported.brought.iter().any(is_rate), "{imported:?}");
    }
}

/// Which program part played the video in Tracker depends on the computer it ran on.
#[test]
fn it_does_not_matter_what_played_the_mp4() {
    let usual = through_an_mp4("played", TRK, 30.0).0;
    let trk = changed(
        "org.opensourcephysics.media.xuggle.XuggleVideo",
        "org.opensourcephysics.media.mov.JSMovieVideo",
    );
    assert_eq!(through_an_mp4("played", &trk, 30.0).0, usual);
}

fn saved() -> (Folder, Box<dyn Foreign>) {
    (
        Folder::new("mine"),
        import::open(Cursor::new(SAVED)).unwrap(),
    )
}

#[test]
fn unpacking_replaces_nothing() {
    let (folder, mut opened) = saved();
    let to = folder.path().join("throw.gif");
    fs::write(&to, "mine").unwrap();
    assert!(import::unpack(&mut *opened, &to, &|| true).is_err());
    assert_eq!(fs::read(&to).unwrap(), b"mine");
}

#[test]
fn unpacking_that_is_stopped_leaves_nothing() {
    let folder = Folder::new("stopped");
    let mut opened = trz(TRK, &vec![7; 1 << 20]);
    let to = folder.path().join("throw.mp4");
    let asked = Cell::new(0);
    let goes_on = || asked.replace(asked.get() + 1) < 1;
    assert!(import::unpack(&mut *opened, &to, &goes_on).is_err());
    assert!(asked.get() > 1, "some of it was written");
    assert!(!to.exists());
}

#[test]
fn a_missing_video_is_called_by_its_name_only() {
    let there = "videos/throw.mp4";
    for path in [
        "C:\\Users\\someone\\throw.mp4",
        "https://example.org/throw.mp4",
    ] {
        let opened = import::open(Cursor::new(changed(there, path))).unwrap();
        let told = import::no_video(&*opened);
        assert!(told.contains("It was called \"throw.mp4\"."), "{told}");
        assert!(
            !told.contains("someone") && !told.contains("example"),
            "{told}"
        );
    }
    let row = import::open(Cursor::new(changed(there, "shots/throw001.PNG"))).unwrap();
    let told = import::no_video(&*row);
    assert!(told.contains("a row of separate pictures"), "{told}");
}

#[test]
fn files_of_other_programs_are_known_by_their_endings() {
    for name in ["a.trk", "a.TRZ", "a/b.c.trz"] {
        assert!(import::is_foreign(Path::new(name)), "{name}");
    }
    for name in ["a.mp4", "trk", "a.motion", "a.trk/b.mov", ""] {
        assert!(!import::is_foreign(Path::new(name)), "{name}");
    }
    assert!(FORMATS.iter().all(|format| !format.endings.is_empty()));
}
