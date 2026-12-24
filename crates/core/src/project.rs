//! Everything a user has set and measured for one video, and its file.

use crate::calibration::{CLICK_SIGMA, Calibration};
use crate::fit::Model;
use crate::geom::{Cov2, Point};
use crate::kinematics::DEFAULT_WINDOW;
use crate::video::Video;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf, Prefix};
use thiserror::Error;

const VERSION: u32 = 1;

/// The object in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    /// Seconds from the first frame of the video, as the file tells it.
    pub time: f64,
    pub pixel: Point,
    /// Zero for the frame where tracking began. That place is what the others are
    /// measured against, so it has no error of its own to state.
    pub cov: Cov2,
    pub radius: f64,
    pub by_hand: bool,
}

impl Mark {
    /// A place put by hand.
    pub fn by_hand(time: f64, pixel: Point, radius: f64) -> Self {
        Self {
            time,
            pixel,
            cov: Cov2::round(CLICK_SIGMA),
            radius,
            by_hand: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    X,
    Y,
}

/// A curve to fit to a position, over all points or between two times.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FitChoice {
    pub axis: Axis,
    pub model: Model,
    pub between: Option<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    version: u32,
    pub video: PathBuf,
    /// Mean frames a second in the file.
    pub rate: f64,
    /// Frames a second when filmed, if the file plays back slower than life.
    pub filmed_at: Option<f64>,
    pub calibration: Calibration,
    /// How many points each speed and acceleration is worked out from.
    pub window: usize,
    pub marks: BTreeMap<usize, Mark>,
    pub fit: Option<FitChoice>,
}

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("Could not read or write the project. {0}")]
    Io(#[from] std::io::Error),
    #[error("This is not a project file, or it is damaged. {0}")]
    Damaged(#[from] serde_json::Error),
    #[error("This project was made by a newer version of the program.")]
    Newer,
    #[error("This project does not say which video it belongs to.")]
    NoVideo,
}

impl Project {
    pub fn new(video: &Video) -> Self {
        Self {
            version: VERSION,
            video: video.path.clone(),
            rate: video.rate(),
            filmed_at: None,
            calibration: Calibration::pixels(video.width, video.height),
            window: DEFAULT_WINDOW,
            marks: BTreeMap::new(),
            fit: None,
        }
    }

    /// Seconds of real time for each second of the file.
    pub fn time_scale(&self) -> f64 {
        match self.filmed_at {
            Some(filmed) if filmed > 0.0 && self.rate > 0.0 => self.rate / filmed,
            _ => 1.0,
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        Ok(write_whole(path, &serde_json::to_vec_pretty(self)?)?)
    }

    /// Read a project. If its video has moved along with it, the new place is
    /// used.
    pub fn open(path: &Path) -> Result<Self, ProjectError> {
        let project: Self = serde_json::from_slice(&fs::read(path)?)?;
        if project.version > VERSION {
            return Err(ProjectError::Newer);
        }
        let (beside, stored) = places(&project.video, path).ok_or(ProjectError::NoVideo)?;
        let video = match stored {
            Some(stored) if !beside.is_file() => stored,
            _ => beside,
        };
        Ok(Self { video, ..project })
    }
}

/// Where a project's video may be: beside the project, and where it was. Projects
/// are passed around, and Windows signs in to any network share it is asked to
/// look at, so this is settled from the text alone, before touching any file.
fn places(video: &Path, project: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let beside = project.with_file_name(plain_name(video.to_str()?)?);
    Some((beside, on_this_computer(video).then(|| video.to_owned())))
}

/// The last part of a path written on any system, if it can only be a file name.
/// Joining anything more to a folder could lead out of it.
fn plain_name(path: &str) -> Option<&str> {
    let name = path.rsplit(['/', '\\']).next()?;
    let drive_or_stream = cfg!(windows) && name.contains(':');
    (!matches!(name, "" | "." | "..") && !drive_or_stream).then_some(name)
}

/// Whether a path is complete and, on Windows, starts with a drive letter. All
/// other forms there can lead to another machine. A drive letter can stand for a
/// share too, but only one this computer's user connected themselves.
fn on_this_computer(path: &Path) -> bool {
    let drive = matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
    path.is_absolute() && (drive || !cfg!(windows))
}

/// Replace a file in one go, so that a failure part way leaves the old one.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    let part = path.with_file_name(name);
    fs::write(&part, bytes)?;
    fs::rename(&part, path).inspect_err(|_| {
        // The first error is the one worth telling.
        let _ = fs::remove_file(&part);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::slice;

    /// Every place that would be looked at, worked out without looking.
    fn looked_at(video: &str, project: &str) -> Vec<PathBuf> {
        match places(Path::new(video), Path::new(project)) {
            Some((beside, stored)) => [Some(beside), stored].into_iter().flatten().collect(),
            None => Vec::new(),
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_project_cannot_send_windows_to_another_machine() {
        let project = r"C:\work\p.json";
        let beside = PathBuf::from(r"C:\work\a.mp4");
        for video in [
            r"\\far.example\share\a.mp4",
            r"//far.example/share/a.mp4",
            r"\/far.example/share\a.mp4",
            r"\\?\UNC\far.example\share\a.mp4",
            r"\\.\UNC\far.example\share\a.mp4",
            r"\??\UNC\far.example\share\a.mp4",
            r"\\?\C:\//far.example/share/a.mp4",
            r"\\?\C:\films\a.mp4",
            r"\\?\GLOBALROOT\Device\Mup\far.example\share\a.mp4",
            r"\films\a.mp4",
            r"C:films\a.mp4",
            r"films\a.mp4",
            r"/Users/someone/a.mp4",
        ] {
            assert_eq!(
                looked_at(video, project).as_slice(),
                slice::from_ref(&beside),
                "{video}"
            );
        }
        for video in [
            r"C:\films\x:a.mp4",
            r"\\far.example\share",
            "a.mp4:",
            r"C:\",
            "..",
            "",
        ] {
            for place in looked_at(video, project) {
                assert!(place.starts_with(r"C:\work"), "{video} gives {place:?}");
                assert!(
                    !place.to_string_lossy()[2..].contains(':'),
                    "{video} gives {place:?}"
                );
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_video_on_a_drive_is_still_found_where_it_was() {
        for video in [r"C:\films\a.mp4", r"Z:\class\a.mp4", "C:/films/a.mp4"] {
            let expected = [PathBuf::from(r"C:\work\a.mp4"), PathBuf::from(video)];
            assert_eq!(looked_at(video, r"C:\work\p.json"), expected);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_project_from_windows_finds_its_video_beside_it() {
        let beside = PathBuf::from("/work/a.mp4");
        assert_eq!(
            looked_at(r"C:\films\a.mp4", "/work/p.json"),
            slice::from_ref(&beside)
        );
        assert_eq!(
            looked_at("../a.mp4", "/work/p.json"),
            slice::from_ref(&beside)
        );
        let stored = PathBuf::from("/films/a.mp4");
        assert_eq!(looked_at("/films/a.mp4", "/work/p.json"), [beside, stored]);
        assert!(looked_at("/films/..", "/work/p.json").is_empty());
    }
}
