//! Projects of the program Tracker, with the sample clip as their video.

use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use tracker_core::demo;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// Two point masses. The first has two points.
pub fn trk() -> String {
    // Made for a clip of 60 frames, as the sample clip is, at half its rate.
    let made = include_str!("../../../core/tests/trk/throw.trk");
    made.replace("33.333333333333336", "16.666666666666668")
}

/// Write `old.trk`, whose video is not with it.
pub fn write_trk(folder: &Path) -> PathBuf {
    let path = folder.join("old.trk");
    fs::write(&path, trk()).unwrap();
    path
}

/// Write `old.trz` with its video in it, called `throw.mp4`.
pub fn write_trz(folder: &Path) -> PathBuf {
    let clip = folder.join("to pack.mp4");
    demo::write(&clip).unwrap();
    let path = folder.join("old.trz");
    fs::write(&path, trz(&fs::read(&clip).unwrap())).unwrap();
    fs::remove_file(clip).unwrap();
    path
}

pub fn trz(video: &[u8]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [("old.trk", trk().as_bytes()), ("videos/throw.mp4", video)] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
