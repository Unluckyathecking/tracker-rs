//! One file that holds a project and its video, to hand in or share.
//!
//! It is a zip with exactly those two files, so nobody needs this program to get at
//! them. Once unzipped, the project finds its video beside it. Both are stored as
//! they are, because a video hardly shrinks and its bytes have to stay the same.

use super::file::{MAX_BYTES, is_device};
use super::write::{clear_old_parts, flush, replace};
use super::{Project, ProjectError};
use crate::archive::{Archive, ArchiveError, MOST_BYTES, is_zip};
use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, Write};
use std::path::Path;
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// What the project is called in the zip.
const PROJECT: &str = "project.json";

/// Endings that systems open as a video. With any other, such as `.exe`, the file would
/// be something else to whoever unzips it.
const VIDEOS: [&str; 16] = [
    "mp4", "mov", "m4v", "avi", "mkv", "webm", "wmv", "flv", "mpg", "mpeg", "ogv", "3gp", "mts",
    "m2ts", "ts", "gif",
];

/// Bytes to read from the video at a time.
const PIECE: usize = 1 << 18;

/// Bytes to write before waiting for the disk. Otherwise a slow USB stick would seem
/// to be done at once, and then not stop for minutes.
const FLUSH: u64 = 16 << 20;

/// Called often with the bytes of video copied so far. The copy goes on for as long
/// as the answer is `true`.
pub type Watch<'a> = &'a dyn Fn(u64) -> bool;

#[derive(Debug, Error)]
pub enum BundleError {
    #[error("It was stopped.")]
    Stopped,
    #[error("The video is larger than 8 GB, which is too large for one file.")]
    TooLarge,
    #[error("The video could not be read. It may have been moved or deleted. ({0})")]
    NoVideo(io::Error),
    #[error("This file does not hold one project and one video.")]
    SomethingElse,
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Archive(ArchiveError),
    #[error("The file could not be read or written. {0}")]
    Io(io::Error),
}

impl From<io::Error> for BundleError {
    /// One of these may have been passed on inside it.
    fn from(why: io::Error) -> Self {
        why.downcast().unwrap_or_else(Self::Io)
    }
}

impl From<ArchiveError> for BundleError {
    fn from(why: ArchiveError) -> Self {
        match why {
            ArchiveError::Io(why) => why.into(),
            why => Self::Archive(why),
        }
    }
}

/// Whether a file holds its video too, or is at least a zip.
pub fn is_bundle(path: &Path) -> io::Result<bool> {
    let mut start = Vec::new();
    File::open(path)?.take(4).read_to_end(&mut start)?;
    Ok(is_zip(&start))
}

/// Save a project and its video in one file. The file is there only once it is whole,
/// and whatever this writes can be opened again.
pub fn save_bundle(
    project: &Project,
    video: &Path,
    to: &Path,
    watch: Watch<'_>,
) -> Result<(), BundleError> {
    let bytes = project.to_bytes()?;
    let video = File::open(video).map_err(BundleError::NoVideo)?;
    let size = video.metadata().map_err(BundleError::NoVideo)?.len();
    if size.saturating_add(bytes.len() as u64) > MOST_BYTES {
        return Err(BundleError::TooLarge);
    }
    clear_old_parts(to);
    let name = stored_name(&project.clip.name);
    let whole = |file: &mut File| fill(file, &bytes, name, video, watch).map_err(io::Error::other);
    Ok(replace(to, whole)?)
}

fn fill(
    file: &File,
    project: &[u8],
    name: &str,
    video: File,
    watch: Watch<'_>,
) -> Result<(), BundleError> {
    // The sizes of a large file need more room, and leaving it for all of them means
    // that every one is written in the same way.
    let options = SimpleFileOptions::DEFAULT
        .compression_method(CompressionMethod::Stored)
        .large_file(true);
    let flushed = Cell::new(0);
    let go_on = |done: u64| {
        if done - flushed.get() >= FLUSH {
            flushed.set(done);
            flush(file)?;
        }
        ask(watch, done)
    };
    let mut zip = ZipWriter::new(file);
    zip.start_file(PROJECT, options).map_err(io::Error::from)?;
    zip.write_all(project)?;
    zip.start_file(name, options).map_err(io::Error::from)?;
    let mut to = Watched::new(&mut zip, go_on);
    // Someone may still be writing to it.
    let mut video = BufReader::with_capacity(PIECE, video.take(MOST_BYTES));
    let done = io::copy(&mut video, &mut to)?;
    zip.finish().map_err(io::Error::from)?;
    // This can take long, and stopping still counts after it.
    flush(file)?;
    Bundle::read(file)?;
    Ok(ask(watch, done)?)
}

fn ask(watch: Watch<'_>, done: u64) -> io::Result<()> {
    if watch(done) {
        Ok(())
    } else {
        Err(io::Error::other(BundleError::Stopped))
    }
}

/// Asks before each piece whether to go on.
struct Watched<W, F> {
    to: W,
    done: u64,
    go_on: F,
}

impl<W: Write, F: FnMut(u64) -> io::Result<()>> Watched<W, F> {
    fn new(to: W, go_on: F) -> Self {
        Self { to, done: 0, go_on }
    }
}

impl<W: Write, F: FnMut(u64) -> io::Result<()>> Write for Watched<W, F> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (self.go_on)(self.done)?;
        let written = self.to.write(bytes)?;
        self.done += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

/// What to call the video in the zip: its own name, unless that is no name of a video
/// or some system could not make a file with it.
fn stored_name(name: &str) -> &str {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    let is_plain = VIDEOS
        .iter()
        .any(|video| ending.eq_ignore_ascii_case(video))
        && !name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        && !is_device(name);
    if is_plain { name } else { "video" }
}

/// An open file with a project and its video.
pub struct Bundle<R> {
    archive: Archive<R>,
    project: Project,
    /// Its place in the zip.
    video: usize,
}

impl Bundle<File> {
    pub fn open(path: &Path) -> Result<Self, BundleError> {
        Self::read(File::open(path)?)
    }
}

impl<R: Read + Seek> Bundle<R> {
    /// Read the project, and leave the video for later.
    pub fn read(reader: R) -> Result<Self, BundleError> {
        let mut archive = Archive::open(reader)?;
        let (project, video) = match archive.names() {
            [first, _] if first == PROJECT => (0, 1),
            [_, second] if second == PROJECT => (1, 0),
            _ => return Err(BundleError::SomethingElse),
        };
        let project = Project::from_bytes(&archive.read(project, MAX_BYTES)?)?;
        Ok(Self {
            archive,
            project,
            video,
        })
    }

    /// It holds the name of the video.
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Bytes that the video says it has. No more than that are ever written.
    pub fn video_size(&self) -> Result<u64, BundleError> {
        Ok(self.archive.size(self.video)?)
    }

    /// Copy the video out and check that every byte is as it was. After an error, what
    /// was written is no use.
    pub fn copy_video(&mut self, to: impl Write, watch: Watch<'_>) -> Result<(), BundleError> {
        let mut to = Watched::new(to, |done| ask(watch, done));
        Ok(self.archive.copy(self.video, &mut to)?)
    }
}
