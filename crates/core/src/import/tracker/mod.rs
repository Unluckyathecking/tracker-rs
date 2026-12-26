//! Opening the project files of Tracker, by Open Source Physics: a `.trk`, which is
//! XML, or a `.trz`, which is a zip with a `.trk` and its video in it.
//!
//! What the parts of a file mean comes from Tracker's public help pages, and from
//! files that their owners have published, never from its source code. Whatever those do
//! not settle is left out, and [`Imported::left_out`] says so.
//!
//! These files come from strangers. Nothing here opens a file, or follows a path or
//! an address that it finds in one. Callers give bytes, and the video.

mod archive;
mod axes;
mod build;
mod tab;
mod tracks;
mod xml;

pub use archive::Archive;

use super::{Foreign, ImportError, Imported};
use crate::video::Video;
use axes::Axes;
use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom, Write};
use std::num::NonZeroUsize;
use tracks::Body;

/// How many times the error of a click a point from such a file is given, before its
/// scatter is looked at. The file does not say how a point was made.
pub const TIMES_A_CLICK: f64 = 4.0;

/// The most bytes a `.trk` can have. The largest seen has 3 million.
pub const MAX_BYTES: usize = 32 << 20;

/// What a `.trk` says, before its video is at hand.
#[derive(Clone, Debug)]
pub struct Opened {
    /// The last part of the video's name.
    video: Option<String>,
    size: Option<(f64, f64)>,
    frames: Option<usize>,
    /// The first frame of the range.
    start: Option<usize>,
    steps: Option<Steps>,
    /// Seconds shown at that first frame.
    start_time: Option<f64>,
    /// Seconds from one frame to the next.
    interval: Option<f64>,
    axes: Axes,
    /// The unit that the masses are in.
    mass_unit: Option<String>,
    bodies: Vec<Body>,
    /// Whether the points were put on pictures that Tracker had changed.
    is_filtered: bool,
    warnings: Vec<String>,
    left_out: Vec<String>,
}

/// Which frames Tracker used, from the first on.
#[derive(Clone, Copy, Debug)]
struct Steps {
    size: NonZeroUsize,
    count: NonZeroUsize,
}

fn damaged(why: impl Into<String>) -> ImportError {
    ImportError::Damaged(why.into())
}

fn refused(why: impl Into<String>) -> ImportError {
    ImportError::Refused(why.into())
}

/// A file, and the zip that it came from, if it did.
struct Whole<R> {
    opened: Opened,
    archive: Option<Archive<R>>,
}

/// Open a `.trk` or a `.trz`. Its name does not matter, only what is in it.
pub fn open<R: Read + Seek + 'static>(mut file: R) -> Result<Box<dyn Foreign>, ImportError> {
    let mut start = Vec::new();
    file.by_ref().take(4).read_to_end(&mut start)?;
    file.seek(SeekFrom::Start(0))?;
    if archive::is_zip(&start) {
        let mut archive = Archive::open(file)?;
        let opened = read(&archive.project()?)?;
        let archive = Some(archive);
        return Ok(Box::new(Whole { opened, archive }));
    }
    let mut bytes = Vec::new();
    // One more than is allowed, so that `read` sees that it is too large.
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(Box::new(Whole::<R> {
        opened: read(&bytes)?,
        archive: None,
    }))
}

impl<R: Read + Seek> Foreign for Whole<R> {
    fn wanted_video(&self) -> Option<&str> {
        self.opened.video_name()
    }

    fn packed_video(&self) -> Option<&str> {
        self.archive.as_ref()?.video_name()
    }

    fn copy_video(&mut self, mut to: &mut dyn Write) -> Result<(), ImportError> {
        match &mut self.archive {
            Some(archive) => archive.copy_video(&mut to),
            None => Ok(()),
        }
    }

    fn project(&self, video: &Video) -> Result<Imported, ImportError> {
        let mut imported = self.opened.project(video)?;
        let left_out = self.archive.as_ref().and_then(Archive::left_out);
        imported.left_out.extend(left_out);
        Ok(imported)
    }
}

/// Read a `.trk`.
pub fn read(bytes: &[u8]) -> Result<Opened, ImportError> {
    if bytes.len() > MAX_BYTES {
        return Err(refused("It is far larger than Tracker's files are."));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::NotTracker)?;
    tab::read(&xml::parse(text)?)
}

impl Opened {
    /// What the file calls its video, without any folder. It is only for asking the
    /// user where the video is.
    pub fn video_name(&self) -> Option<&str> {
        self.video.as_deref()
    }
}

/// A number for people, to four figures.
fn short(value: f64) -> String {
    let rounded: f64 = format!("{value:.3e}").parse().unwrap_or(value);
    if rounded == 0.0 || (1e-4..1e7).contains(&rounded.abs()) {
        rounded.to_string()
    } else {
        format!("{rounded:e}")
    }
}

/// `1 point` or `2 points`.
fn counted(n: usize, thing: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {thing}{s}")
}

/// Names from a file on one line, however many there are.
fn named(names: &BTreeSet<String>) -> String {
    const MOST: usize = 8;
    let first: Vec<&str> = names.iter().map(String::as_str).take(MOST).collect();
    match names.len() - first.len() {
        0 => first.join(", "),
        more => format!("{} and {more} more", first.join(", ")),
    }
}
