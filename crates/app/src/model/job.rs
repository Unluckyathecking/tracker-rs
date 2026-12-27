//! The one interface between the window and whatever decodes, tracks and saves.

use super::{Answer, Effect, Report, Work};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracker_core::export::{Format, Origin, Picture as GraphPicture, PictureFormat};
use tracker_core::follow::{Circle, Step};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::Project;
use tracker_core::table::Table;
use tracker_core::track::Guess;
use tracker_core::video::Offer;

/// All that a file with the table is made from, as it was when the user asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct TableToSave {
    pub format: &'static Format,
    pub table: Table,
    pub origin: Origin,
}

/// Something to do away from the thread that draws.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// Open a video or a saved project. A picture or a folder is looked at first, and may
    /// be answered with [`News::Offered`].
    Open(PathBuf),
    /// The same for several pictures.
    OpenSeveral(Vec<PathBuf>),
    /// Open these pictures as one clip, once the user has chosen them.
    OpenPictures(Vec<PathBuf>),
    /// Open a project with the video that the user found for it.
    Attach {
        waiting: Box<NoVideo>,
        video: PathBuf,
    },
    /// Open a project with those of its pictures that are there. The others are missing.
    AttachSome(Box<NoVideo>),
    /// Open a project of another program with the video that the user found for it.
    Import {
        file: PathBuf,
        video: PathBuf,
    },
    /// Open work that a crash left behind, if its video can be found without asking.
    Recover(Box<NoVideo>),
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
    /// Say what could be meant by pointing at this place in the picture. There is an
    /// answer to each, [`News::Looked`].
    Look {
        request: u64,
        picture: Arc<Yuv>,
        at: Point,
    },
    /// Follow what the circle holds from frame `start` to frame `end`. Its marks get the
    /// number `run`.
    Follow {
        start: usize,
        end: usize,
        circle: Circle,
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
        table: Box<TableToSave>,
        to: PathBuf,
    },
    /// Save a picture of the graph.
    SavePicture {
        picture: Box<GraphPicture>,
        format: &'static PictureFormat,
        to: PathBuf,
    },
    /// Do something slow for a tool. It takes the place of the work before.
    Work(Work),
    StopWork,
    /// Put these effects on the pictures of these frames, on `first` before the others, and
    /// deliver each as [`News::Painted`]. Then comes [`News::AllPainted`]. A later request
    /// replaces this one.
    Paint {
        request: u64,
        effects: Vec<Effect>,
        first: usize,
        from: usize,
        to: usize,
    },
    /// The rest of what was asked for is not wanted now. More may be later.
    PausePainting,
    /// There are no effects any more, so nothing has to be kept for them.
    StopPainting,
}

/// What came of it.
#[derive(Clone, Debug)]
pub enum News {
    Opened(Box<Opened>),
    /// The same, from a file of another program. The project is in no file of ours yet.
    Imported(Box<Opened>, Box<Report>),
    /// The project is sound, but the user has to find its video.
    VideoMissing(Box<NoVideo>),
    /// The same, for a file of another program.
    VideoWanted(Box<Wanted>),
    NotOpened(String),
    /// Pictures that can be opened together, for the user to choose.
    Offered(Box<Offer>),
    Picture(Picture),
    /// This request to show pictures is done. Any that did not come cannot be shown.
    Shown {
        request: u64,
    },
    /// A picture with the effects of this request on it.
    Painted {
        request: u64,
        picture: Picture,
        /// Whether some frames that belong in it are not, as they cannot be read.
        has_gaps: bool,
    },
    /// This request is done. Any that did not come cannot be made.
    AllPainted {
        request: u64,
    },
    Looked {
        request: u64,
        guess: Guess,
    },
    /// What following found in one frame. The first is the frame that was clicked.
    /// Its picture comes as [`Self::Picture`], and is not looked at here.
    Step(Box<Step>),
    /// Nothing more will come from this run.
    FollowingEnded,
    /// Tracking could not start, or the video failed part way.
    FollowingFailed(String),
    Saved {
        to: PathBuf,
        version: Version,
        /// If the clip came inside a file of another program.
        video: Option<Placed>,
    },
    /// Not saved, because the file is not as this window last read or wrote it.
    ChangedElsewhere {
        to: PathBuf,
        version: Version,
    },
    TableSaved(PathBuf),
    PictureSaved(PathBuf),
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

    /// Give files still being written a last chance, as the program is about to end.
    /// There can be news of them afterwards.
    fn finish(&mut self) {}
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
    /// Where the project was read from. `None` for work that a crash left behind.
    pub file: Option<PathBuf>,
    /// Which work it is, if a crash left it behind.
    pub recovered: Option<u64>,
    /// What was wrong with the video that was tried, if one was.
    pub why: Option<String>,
    /// Beside this picture are some of its pictures, but not all.
    pub some_at: Option<PathBuf>,
}

/// A file of another program that does not hold its video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub file: PathBuf,
    /// Says which video it is, and never where the file says that it was.
    pub which: String,
    /// What was wrong with the video that was tried, if one was.
    pub why: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub clip: Clip,
    pub project: Project,
    /// Where the project was read from. `None` for one that was never saved.
    pub file: Option<PathBuf>,
    /// Which work it is, if a crash left it behind. Then it is not saved yet.
    pub recovered: Option<u64>,
}

/// The video that belongs beside a project just saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Its name there, which may be new.
    pub name: String,
    /// Not if the video had been cleared away, so that there was nothing to copy.
    pub is_there: bool,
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
    /// Shared, as a copy of a large one takes a while.
    pub image: Arc<Yuv>,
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
