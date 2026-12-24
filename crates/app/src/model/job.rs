//! The one interface between the window and whatever decodes, tracks and saves.

use super::{Answer, Work};
use std::path::{Path, PathBuf};
use tracker_core::follow::{Step, Target};
use tracker_core::image::Yuv;
use tracker_core::project::Project;

/// Something to do away from the thread that draws.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// Open a video or a saved project.
    Open(PathBuf),
    /// Open a project with the video that the user found for it.
    Attach {
        waiting: Box<NoVideo>,
        video: PathBuf,
    },
    /// Make the sample clip and open it.
    Sample,
    /// Give up on whatever is being opened.
    StopOpening,
    /// Deliver these pictures, in order, and then [`News::Shown`]. A later request
    /// replaces this one.
    Show {
        request: u64,
        from: usize,
        to: usize,
    },
    /// Follow what is at `target` from frame `start` on. Its marks get the number
    /// `run`.
    Follow {
        start: usize,
        target: Target,
        run: u32,
    },
    StopFollowing,
    /// Unless it may `replace` what is there, a file that something else has changed
    /// is left alone.
    Save {
        project: Box<Project>,
        to: PathBuf,
        version: Version,
        replace: bool,
    },
    SaveTable {
        text: String,
        to: PathBuf,
    },
    /// Save the project and the open video in one file.
    Share {
        project: Box<Project>,
        to: PathBuf,
    },
    /// Give up on the file that a video is being copied into.
    StopCopying,
    /// Do something slow for a tool. It takes the place of the work before.
    Work(Work),
    StopWork,
}

/// What came of it.
#[derive(Clone, Debug)]
pub enum News {
    Opened(Box<Opened>),
    /// The project is sound, but the user has to find its video.
    VideoMissing(Box<NoVideo>),
    NotOpened(String),
    Picture(Picture),
    /// This request to show pictures is done. Any that did not come cannot be shown.
    Shown {
        request: u64,
    },
    /// What following found in one frame. The first is the frame that was clicked.
    /// Its picture comes as [`Self::Picture`], and is not looked at here.
    Step(Step),
    /// Nothing more will come from this run.
    FollowingEnded,
    /// Tracking could not start, or the video failed part way.
    FollowingFailed(String),
    Saved {
        to: PathBuf,
        version: Version,
    },
    /// Not saved, because the file is not as this window last read or wrote it.
    ChangedElsewhere {
        to: PathBuf,
        version: Version,
    },
    TableSaved(PathBuf),
    /// So much of the video, in hundredths, is in the file being written.
    Copying(u8),
    /// The project and its video are in this file, which has so many bytes.
    Shared {
        to: PathBuf,
        size: u64,
    },
    /// This file was not written, because the user stopped it.
    CopyStopped(PathBuf),
    /// So much of the video, in hundredths, is out of the file being opened.
    Unpacking(u8),
    /// The work of the tool with this key has ended.
    WorkDone {
        tool: &'static str,
        answer: Result<Answer, String>,
    },
    /// Something could not be saved.
    Failed(String),
}

/// Runs jobs in the background. News of a clip that has been replaced, of one that
/// was given up, or of a run that has been stopped, must not be passed on.
pub trait Engine {
    fn start(&mut self, job: Job);
    fn news(&mut self) -> Option<News>;
}

/// Which state of which clip was saved. A slow disk can take so long that something
/// else is open by then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub clip: u64,
    pub revision: u64,
}

/// A project waiting for its video.
#[derive(Clone, Debug, PartialEq)]
pub struct NoVideo {
    pub project: Project,
    /// Where the project was read from.
    pub file: PathBuf,
    /// What was wrong with the video that was tried, if one was.
    pub why: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub clip: Clip,
    pub project: Project,
    /// Where the project was read from. `None` for a new one.
    pub file: Option<PathBuf>,
}

/// What the window needs to know about a video.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub name: String,
    pub width: usize,
    pub height: usize,
    /// Seconds from the first frame to each frame. Never empty.
    pub times: Vec<f64>,
    /// Whether this is the program's own sample.
    pub sample: bool,
}

impl Clip {
    pub fn last(&self) -> usize {
        self.times.len().saturating_sub(1)
    }

    pub fn time(&self, frame: usize) -> f64 {
        self.times.get(frame).copied().unwrap_or(0.0)
    }
}

/// A picture of the video at full size, as it was decoded. That takes less than half
/// the room it would take ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub frame: usize,
    pub image: Yuv,
}

/// Endings of project files. The command line lets people choose, and the files
/// hold JSON.
const PROJECT_ENDINGS: [&str; 2] = [crate::PROJECT_ENDING, "json"];

/// Whether a file's name says it is a project and not a video.
pub fn is_project(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PROJECT_ENDINGS.iter().any(|p| e.eq_ignore_ascii_case(p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_are_told_from_videos_by_their_names() {
        for (name, expected) in [
            ("throw.motion", true),
            ("throw.MOTION", true),
            ("throw.json", true),
            ("throw.mp4", false),
            ("motion", false),
        ] {
            assert_eq!(is_project(Path::new(name)), expected, "{name}");
        }
    }
}
