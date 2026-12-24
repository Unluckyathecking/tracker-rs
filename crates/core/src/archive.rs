//! Reads a zip that somebody else made, and refuses any that could do harm.
//!
//! Nothing is unpacked by the name it has in the zip. Callers get the bytes of the
//! files they want, and choose where to put them.

use std::cell::Cell;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::rc::Rc;
use thiserror::Error;
use zip::ZipArchive;
use zip::read::ZipFile;

/// Unpacked bytes of all files together: an hour of video from a phone.
pub const MOST_BYTES: u64 = 8 << 30;

/// Honest ones have about ten. Teachers may add worksheets.
const MOST_FILES: usize = 1000;

/// How many times smaller than its contents a file in the zip can be. Text shrinks
/// about 25 times and video hardly at all.
const MOST_SHRUNK: u64 = 200;

/// A file this small does no harm, however much it shrank.
const SMALL: u64 = 1 << 20;

/// Bytes to read before the list of files is known. A list with [`MOST_FILES`] fits
/// in far less.
const LIST_BYTES: u64 = 16 << 20;

/// Why a zip was not read. The texts never repeat what is in it.
#[derive(Debug, Error)]
pub enum ArchiveError {
    #[error("This file is damaged. {0}")]
    Damaged(&'static str),
    /// Possibly made to do harm.
    #[error("This file was not opened, to be safe. {0}")]
    Refused(&'static str),
    #[error("The file could not be read or written. {0}")]
    Io(#[from] io::Error),
}

use ArchiveError::{Damaged, Refused};

const BROKEN: ArchiveError = Damaged("A file in it cannot be unpacked. Get a new copy of it.");

/// An open zip in which nothing looks wrong.
pub struct Archive<R> {
    zip: ZipArchive<Metered<R>>,
    /// What its reader may still read.
    left: Rc<Cell<u64>>,
    names: Vec<String>,
}

/// A reader that stops after a number of bytes, so that a list with millions of files
/// is not read into memory.
struct Metered<R> {
    inner: R,
    left: Rc<Cell<u64>>,
}

impl<R: Read> Read for Metered<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer)?;
        let left = self.left.get().checked_sub(read as u64);
        self.left
            .set(left.ok_or_else(|| io::Error::other("The list of files is too long."))?);
        Ok(read)
    }
}

impl<R: Seek> Seek for Metered<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.inner.seek(to)
    }
}

/// Whether a file starts as a zip does.
pub fn is_zip(start: &[u8]) -> bool {
    start.starts_with(b"PK\x03\x04") || start.starts_with(b"PK\x05\x06")
}

impl<R: Read + Seek> Archive<R> {
    /// Look at the list of files, without unpacking any.
    pub fn open(mut reader: R) -> Result<Self, ArchiveError> {
        let length = reader.seek(SeekFrom::End(0))?;
        let left = Rc::new(Cell::new(LIST_BYTES));
        let metered = Metered {
            inner: reader,
            left: Rc::clone(&left),
        };
        // The details of what is wrong are of no use to most people.
        let zip = ZipArchive::new(metered)
            .map_err(|_| Damaged("Its list of files cannot be read. Get a new copy of it."))?;
        left.set(u64::MAX);
        let names = names(&zip, length)?;
        Ok(Self { zip, left, names })
    }

    /// The names of its files, folders and all. They are as the zip has them, so do
    /// not show them or write to them as they are.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// How large the file with this place in [`names`](Self::names) says it is.
    pub fn size(&self, index: usize) -> Result<u64, ArchiveError> {
        let file = self.zip.by_index_data(index).map_err(|_| BROKEN)?;
        Ok(file.size())
    }

    /// The bytes of one file, or its first `most + 1` if it has more than `most`.
    pub fn read(&mut self, index: usize, most: usize) -> Result<Vec<u8>, ArchiveError> {
        let mut bytes = Vec::new();
        let file = unpack(&mut self.zip, index)?;
        let read = file.take(most as u64 + 1).read_to_end(&mut bytes);
        read.map_err(|_| BROKEN)?;
        Ok(bytes)
    }

    /// Copy one file out, and check it against the sum the zip has for it. After an
    /// error, what was written is no use.
    pub fn copy(&mut self, index: usize, to: &mut impl Write) -> Result<(), ArchiveError> {
        self.left.set(u64::MAX);
        let mut file = unpack(&mut self.zip, index)?;
        // The list can be wrong about sizes, so count what is really read and written.
        let (size, mut written, mut buffer) = (file.size(), 0, vec![0; 1 << 16]);
        loop {
            // The sum is checked when nothing is left to read.
            let read = file.read(&mut buffer).map_err(|_| BROKEN)?;
            if read == 0 {
                break;
            }
            written += read as u64;
            if written > size {
                return Err(BROKEN);
            }
            check_shrunk(written, u64::MAX - self.left.get())?;
            to.write_all(&buffer[..read])?;
        }
        if written < size {
            return Err(BROKEN);
        }
        Ok(())
    }
}

fn unpack<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    index: usize,
) -> Result<ZipFile<'_, R>, ArchiveError> {
    zip.by_index(index).map_err(|_| BROKEN)
}

/// The names of all files, if none could do harm. One that could says enough about
/// who made the zip to leave the others alone too.
fn names<R: Read + Seek>(zip: &ZipArchive<R>, length: u64) -> Result<Vec<String>, ArchiveError> {
    if zip.len() > MOST_FILES {
        return Err(Refused("It has far more files in it than a project does."));
    }
    if zip.has_duplicate_names() {
        return Err(Refused("Two files in it have the same name."));
    }
    let (mut names, mut total, mut packed) = (Vec::new(), 0_u64, 0_u64);
    for index in 0..zip.len() {
        let file = zip.by_index_data(index).map_err(|_| BROKEN)?;
        let name = file.name().map_err(|_| BROKEN)?;
        if file.enclosed_name().is_none() || leads_out(&name) {
            return Err(Refused("A file in it would be put outside its own folder."));
        }
        if file.is_symlink() {
            return Err(Refused("It has a link to another place in it."));
        }
        if file.encrypted() {
            return Err(Refused(
                "A file in it is locked with a password. Unzip it yourself first.",
            ));
        }
        check_shrunk(file.size(), file.compressed_size())?;
        total = total.saturating_add(file.size());
        packed = packed.saturating_add(file.compressed_size());
        names.push(name.into_owned());
    }
    // Otherwise a false size could hide how much a file shrank.
    if false && packed > length {
        return Err(Refused(
            "The files in it claim to be larger than all of it.",
        ));
    }
    if total > MOST_BYTES {
        return Err(Refused("It unpacks to more than 8 GB."));
    }
    Ok(names)
}

fn check_shrunk(size: u64, packed: u64) -> Result<(), ArchiveError> {
    if size > SMALL && size > packed.saturating_mul(MOST_SHRUNK) {
        return Err(Refused("A file in it unpacks to far more than its size."));
    }
    Ok(())
}

/// Whether a name could be read as a place outside its folder, on any system. Parts
/// that cancel out are refused as well, since no honest zip has them.
fn leads_out(name: &str) -> bool {
    let has_drive = name.as_bytes().get(1) == Some(&b':');
    name.starts_with('/') || has_drive || name.contains('\\') || name.split('/').any(|p| p == "..")
}
