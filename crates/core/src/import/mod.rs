//! Opening project files that other programs made.
//!
//! [`open`] is the only way in. Each format has a module of its own that shares nothing
//! with the others. To add one, write its module and let [`open`] choose it by what is in
//! the file.
//!
//! These files come from strangers, so a reader must set limits, must follow no path or
//! address that it finds in one, and must say in [`Imported::left_out`] what it did not use.

pub mod tracker;

use crate::project::Project;
use crate::video::Video;
use std::io::{self, Read, Seek, Write};
use thiserror::Error;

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
