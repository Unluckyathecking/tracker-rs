//! A clip as a new video, with the track drawn on it.
//!
//! Every frame keeps its own time, which phones do not space evenly. Marks are in pixels
//! of the picture as it is shown, after it has been turned and its pixels made square,
//! and so are the pictures drawn on here.

mod drawings;
mod letters;
mod overlay;
mod shots;

use crate::drawing::Drawing;
use crate::project::{ClipRange, Project, ProjectError};
use crate::trail::Trail;
use crate::video::{Picture, Stop, Video, VideoError, encode_timed};
use overlay::Overlay;
use shots::Shots;
use std::path::Path;
use thiserror::Error;

/// What tells the points of objects apart besides their colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Circle,
    Diamond,
    Up,
    Down,
    Cross,
    Plus,
}

/// How to draw one object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// Its place in the project.
    pub object: usize,
    pub name: String,
    pub colour: [u8; 3],
    pub shape: Shape,
    /// How much of it to draw. If nothing says so, a line grows from point to point.
    pub trail: Option<Trail>,
}

#[derive(Debug, Error)]
pub enum FilmError {
    #[error(transparent)]
    Video(#[from] VideoError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("The first and last frames do not fit the video, which has frames 0 to {last}.")]
    NoSuchFrames { last: usize },
    #[error("The picture is too large to draw on.")]
    TooLarge,
}

/// What to write, from the video of its project.
#[derive(Clone, Debug)]
pub struct Film {
    pub project: Project,
    pub range: ClipRange,
    /// The objects to draw. The last one is on top.
    pub tracks: Vec<Track>,
    /// For the ring around each object where it is now.
    pub ring: [u8; 3],
    /// Which way x and y go, from the zero point.
    pub axes: bool,
    /// The names of the objects, the labels of their points, and the time as in the table.
    pub words: bool,
    /// What a person has drawn on the clip.
    pub drawings: Vec<Drawing>,
}

impl Film {
    /// How many pictures it has, if all of them can be read.
    pub fn frames(&self) -> usize {
        let ClipRange { start, end, step } = self.range;
        end.saturating_sub(start) / step + 1
    }

    /// Write it as an MP4, over anything of that name, and give what the user should be
    /// told about it, which is often nothing. `each` is told how many pictures have been
    /// drawn so far.
    ///
    /// If this fails or is stopped, part of a file may be left.
    pub fn write(
        &self,
        video: &Video,
        to: &Path,
        stop: &Stop,
        each: impl FnMut(usize),
    ) -> Result<Vec<String>, FilmError> {
        self.project.clip.check(video)?;
        let last = video.frame_count() - 1;
        if self.range.start > self.range.end || self.range.end > last {
            return Err(FilmError::NoSuchFrames { last });
        }
        let picture = largest(video.width, video.height);
        let size = picture.size(video.width, video.height);
        let overlay = Overlay::new(self, video, size).ok_or(FilmError::TooLarge)?;
        let mut notes = overlay.notes();
        let mut shots = Shots::new((self, video), picture, overlay, stop, each)?;
        let even = (size.0.next_multiple_of(2), size.1.next_multiple_of(2));
        encode_timed(to, even, &mut shots, stop)?;
        notes.extend(shots.note());
        Ok(notes)
    }
}

/// Pictures as large as they are, or as large as this kind of video can be.
fn largest(width: usize, height: usize) -> Picture {
    const LONGEST: usize = 8190;
    Picture::Rgba {
        max_width: LONGEST.min(LONGEST * width / height.max(1)).max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huge_pictures_are_made_to_fit() {
        for (size, expected) in [
            ((640, 480), (640, 480)),
            ((8190, 100), (8190, 100)),
            ((16380, 8000), (8190, 4000)),
            ((4000, 16380), (2000, 8190)),
        ] {
            assert_eq!(largest(size.0, size.1).size(size.0, size.1), expected);
        }
    }
}
