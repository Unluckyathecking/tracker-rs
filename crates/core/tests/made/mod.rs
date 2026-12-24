//! Awkward clips, made by ffmpeg.

use std::path::{Path, PathBuf};
use std::process::Command;
use tracker_core::video::find_ffmpeg;

/// Deleted when dropped.
pub struct Clip(pub PathBuf);

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn clip(name: &str) -> Clip {
    Clip(std::env::temp_dir().join(format!("tracker-{}-{name}", std::process::id())))
}

/// Where another ffmpeg has already made these clips, for one that cannot write them.
pub fn ready_made() -> Option<PathBuf> {
    std::env::var_os("TRACKER_CLIPS").map(PathBuf::from)
}

/// Turn one clip into another. No two may have the same name.
///
/// With `TRACKER_CLIPS` set this copies the clip from that folder instead, and with
/// `TRACKER_SAVE_CLIPS` it leaves a copy there.
pub fn convert(before: &[&str], from: &Path, after: &[&str], name: &str) -> Clip {
    let file = clip(name);
    if let Some(folder) = ready_made() {
        let ready = folder.join(name);
        let copied = std::fs::copy(&ready, &file.0);
        copied.unwrap_or_else(|why| panic!("{}: {why}", ready.display()));
        return file;
    }
    let made = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-nostdin", "-y"])
        .args(before)
        .arg("-i")
        .arg(from)
        .args(after)
        .arg(&file.0)
        .status()
        .unwrap();
    assert!(made.success());
    if let Some(folder) = std::env::var_os("TRACKER_SAVE_CLIPS") {
        let saved = Path::new(&folder).join(name);
        assert!(!saved.exists(), "two clips are called {name}");
        std::fs::copy(&file.0, saved).unwrap();
    }
    file
}
