//! A clip with what was measured drawn on it, to show or hand in: a video, an animated
//! GIF or numbered pictures.
//!
//! Every frame keeps its own time, which phones do not space evenly.

mod gif;
mod letters;
mod overlay;
mod part;
mod pictures;
mod shots;

use crate::calibration::CalibrationError;
use crate::project::{ClipRange, Project, ProjectError};
use crate::video::{Picture, Stop, Video, VideoError, encode_timed};
use overlay::Overlay;
use part::Part;
use shots::Shots;
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use thiserror::Error;

/// What to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An MP4 video.
    Video,
    /// An animated GIF, which can be put on a slide or a web page.
    Gif,
    /// A new folder of PNG pictures numbered by frame, and a table of their times.
    Pictures,
}

/// What to draw on each picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Show {
    /// A ring around each object where it is now.
    pub marks: bool,
    /// Where each object has been.
    pub trails: bool,
    /// Which way x and y go, from the zero point.
    pub axes: bool,
    /// The names of the objects and axes, and the time.
    pub labels: bool,
}

#[derive(Debug, Error)]
pub enum FilmError {
    #[error(transparent)]
    Video(#[from] VideoError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Calibration(#[from] CalibrationError),
    #[error("Could not write it. {0}")]
    Io(#[from] io::Error),
    #[error("The first and last frames do not fit the video, which has frames 0 to {last}.")]
    NoSuchFrames { last: usize },
    #[error("That is the clip itself, which is never replaced. Choose another name.")]
    IsTheClip,
    #[error("The name has to end in .{0}.")]
    Ending(&'static str),
    #[error("{0} already exists. Choose another name.")]
    Exists(String),
    #[error("Its pictures are too large for a GIF. Choose a smaller width.")]
    TooLarge,
    #[error("One picture lasts over ten minutes, which a GIF cannot do. Make a video instead.")]
    TooLong,
    #[error("There is no folder at {0}. Make it first, or choose another.")]
    NoFolder(String),
}

/// A film to write from a project and its video.
#[derive(Clone, Debug)]
pub struct Film<'a> {
    pub video: &'a Video,
    pub project: &'a Project,
    pub kind: Kind,
    /// Which frames. At first those that the project uses.
    pub range: ClipRange,
    pub show: Show,
    /// Wider pictures are made smaller.
    pub max_width: usize,
    /// Whether a file of that name may be replaced. The clip itself never is, nor is a
    /// folder with anything in it.
    pub replace: bool,
}

impl Kind {
    /// What the name of a file has to end in.
    pub fn ending(self) -> Option<&'static str> {
        match self {
            Self::Video => Some("mp4"),
            Self::Gif => Some("gif"),
            Self::Pictures => None,
        }
    }
}

impl Default for Show {
    fn default() -> Self {
        Self {
            marks: true,
            trails: true,
            axes: true,
            labels: true,
        }
    }
}

impl<'a> Film<'a> {
    pub fn new(video: &'a Video, project: &'a Project, kind: Kind) -> Self {
        // A GIF is many times the size of a video.
        const GIF_WIDTH: usize = 640;
        let whole = ClipRange {
            start: 0,
            end: video.frame_count() - 1,
            step: NonZeroUsize::MIN,
        };
        Self {
            video,
            project,
            kind,
            range: project.range.unwrap_or(whole),
            show: Show::default(),
            max_width: match kind {
                Kind::Gif => GIF_WIDTH,
                _ => usize::MAX,
            },
            replace: false,
        }
    }

    /// Write it, and give what the user should be told about it, which is often
    /// nothing. `each` is told how many frames have been drawn so far.
    ///
    /// Nothing is there under that name until all of it is written. If this fails or is
    /// stopped, nothing is left behind.
    pub fn write(
        &self,
        to: &Path,
        stop: &Stop,
        each: impl FnMut(usize),
    ) -> Result<Vec<String>, FilmError> {
        self.project.clip.check(self.video)?;
        let last = self.video.frame_count() - 1;
        if self.range.start > self.range.end || self.range.end > last {
            return Err(FilmError::NoSuchFrames { last });
        }
        let to = std::path::absolute(to)?;
        part::check(&to, self)?;
        let picture = Picture::Rgba {
            max_width: self.max_width.max(1),
        };
        let size = picture.size(self.video.width, self.video.height);
        let overlay = Overlay::new(self, size)?;
        let mut notes = overlay.notes();
        let part = Part::beside(&to, self.kind)?;
        let mut shots = Shots::new(self, picture, &overlay, stop, each)?;
        match self.kind {
            Kind::Video => {
                let even = (size.0.next_multiple_of(2), size.1.next_multiple_of(2));
                encode_timed(part.path(), even, shots.by_ref().map(shots::evened), stop)?;
            }
            Kind::Gif => notes.extend(gif::write(part.path(), size, shots.by_ref())?),
            Kind::Pictures => pictures::write(part.path(), size, &overlay, shots.by_ref())?,
        }
        notes.extend(shots.note());
        drop(shots);
        stop.check()?;
        part::check(&to, self)?;
        part.finish(&to)?;
        Ok(notes)
    }
}
