//! Opening project files that other programs made.
//!
//! [`open`] is the only way in. Each format has a module of its own that shares nothing
//! with the others. To add one, write its module, let [`open`] choose it by what is in the
//! file, and add it to [`FORMATS`]. The window then offers it too.
//!
//! These files come from strangers, so a reader must set limits, must follow no path or
//! address that it finds in one, and must say in [`Imported::left_out`] what it did not use.

pub mod tracker;

use crate::project::{Project, flush, quoted};
use crate::video::Video;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use thiserror::Error;

/// Files that a program writes.
#[derive(Clone, Copy, Debug)]
pub struct Format {
    /// The name of the program.
    pub program: &'static str,
    /// How the names of its files end. That is only to tell them from videos before they
    /// are opened. What is in a file decides how it is read.
    pub endings: &'static [&'static str],
}

/// All that [`open`] knows.
pub const FORMATS: &[Format] = &[Format {
    program: "Tracker",
    endings: &["trk", "trz"],
}];

/// Whether a file's name says that another program's project is in it.
pub fn is_foreign(path: &Path) -> bool {
    has_ending(path, FORMATS.iter().flat_map(|format| format.endings))
}

fn has_ending<'a>(path: &Path, mut endings: impl Iterator<Item = &'a &'a str>) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| endings.any(|one| ending.eq_ignore_ascii_case(one)))
}

/// A file of another program that has been read, and waits for its video.
pub trait Foreign {
    /// What the file calls its video, without any folder. It is only for asking the user
    /// where the video is.
    fn wanted_video(&self) -> Option<&str>;

    /// What the video inside the file is called, if there is one. It is a plain name,
    /// without a folder.
    fn packed_video(&self) -> Option<&str>;

    /// Copy out the video inside the file, if there is one. After an error, what was
    /// written is no use.
    fn copy_video(&mut self, to: &mut dyn Write) -> Result<(), ImportError>;

    /// The project, on the video that the user or the file gave.
    fn project(&self, video: &Video) -> Result<Imported, ImportError>;
}

/// A project made from such a file, and what to tell the user about it.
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
    /// Nothing that the other program writes, and possibly made to do harm.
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

/// Read a file of another program. This opens no other file, whatever is in this one.
pub fn open(file: impl Read + Seek + 'static) -> Result<Box<dyn Foreign>, ImportError> {
    tracker::open(file)
}

/// Put the video from a file at `to`, where nothing may be yet. After an error, or once
/// `goes_on` says no, there is nothing there.
pub fn unpack(
    foreign: &mut dyn Foreign,
    to: &Path,
    goes_on: &dyn Fn() -> bool,
) -> Result<(), ImportError> {
    let file = File::create_new(to)?;
    fill(file, foreign, goes_on).inspect_err(|_| {
        // The first error is the one to tell.
        let _ = fs::remove_file(to);
    })
}

/// The file is closed after this, as Windows removes no open one.
fn fill(
    mut file: File,
    foreign: &mut dyn Foreign,
    goes_on: &dyn Fn() -> bool,
) -> Result<(), ImportError> {
    foreign.copy_video(&mut Stoppable {
        to: &mut file,
        goes_on,
    })?;
    // Some disks only say that they are full when asked to finish.
    Ok(flush(&file)?)
}

struct Stoppable<'a> {
    to: &'a mut File,
    goes_on: &'a dyn Fn() -> bool,
}

impl Write for Stoppable<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if (self.goes_on)() {
            self.to.write(bytes)
        } else {
            Err(io::Error::other("It was stopped."))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

/// Endings of single pictures. Some programs use a row of them as a video.
const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "tif"];

/// What to tell someone whose file does not hold its video, up to how to give it here.
pub fn no_video(foreign: &dyn Foreign) -> String {
    let wanted = foreign.wanted_video();
    let is_picture = |name: &&str| has_ending(Path::new(name), PICTURES.iter());
    if let Some(picture) = wanted.filter(is_picture) {
        return format!(
            "The video of this project is a row of separate pictures, such as {}, which cannot be \
             opened here. Make one video from them with another program, with every picture once, \
             in the same order and at the same size.",
            quoted(picture)
        );
    }
    let called = wanted.map(|video| format!(" It was called {}.", quoted(video)));
    format!(
        "This file does not have its video in it.{} Find it on your computer.",
        called.unwrap_or_default()
    )
}
