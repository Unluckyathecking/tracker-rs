//! Opening the project files of Tracker, by Open Source Physics: a `.trk`, which is
//! XML, or a `.trz`, which is a zip with a `.trk` and its video in it.
//!
//! What the parts of a file mean comes from Tracker's public help pages, and from
//! files that their owners have published. Whatever those do not settle is left out,
//! and [`Imported::left_out`] says so.
//!
//! These files come from strangers. Nothing here opens a file, or follows a path or
//! an address that it finds in one. Callers give bytes, and the video.

mod archive;
mod axes;
mod build;
mod tab;
mod tracks;
mod xml;

pub use archive::{Archive, is_zip};

use crate::project::Project;
use axes::Axes;
use std::collections::BTreeSet;
use std::io;
use std::num::NonZeroUsize;
use thiserror::Error;
use tracks::Body;

/// How well a point from such a file is known, in pixels, before its scatter is
/// looked at. The file does not say how a point was made, so this is four times what
/// a careful click is given.
pub const UNKNOWN_SIGMA: f64 = 4.0 * crate::calibration::CLICK_SIGMA;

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

/// A project made from a Tracker file, and what to tell the user about it.
#[derive(Clone, Debug)]
pub struct Imported {
    pub project: Project,
    /// Red, green and blue of each object, in the order of the project's objects. A
    /// project has no place for them.
    pub colours: Vec<Option<[u8; 3]>>,
    /// What came across, a sentence each.
    pub brought: Vec<String>,
    /// What to know before trusting the numbers.
    pub warnings: Vec<String>,
    /// What did not come across.
    pub left_out: Vec<String>,
}

/// Why a file was not opened. The texts never repeat the file as it is.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error(
        "This is not a project from Tracker. If it is a list of tabs, open the file of one tab instead."
    )]
    NotTracker,
    #[error("This file is damaged. {0}")]
    Damaged(String),
    /// Nothing that Tracker writes, and possibly made to do harm.
    #[error("This file was not opened, to be safe. {0}")]
    Refused(String),
    #[error("{0}")]
    OtherVideo(String),
    /// More than one file in a zip could be the one that is wanted.
    #[error("{0}")]
    Several(String),
    #[error("The file could not be read or written. {0}")]
    Io(#[from] io::Error),
}

fn damaged(why: impl Into<String>) -> ImportError {
    ImportError::Damaged(why.into())
}

fn refused(why: impl Into<String>) -> ImportError {
    ImportError::Refused(why.into())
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
