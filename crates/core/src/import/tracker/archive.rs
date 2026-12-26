//! A `.trz`: a zip with a `.trk` in it, and its video in a folder called `videos`
//! beside that.
//!
//! Nothing is unpacked by the name it has in the zip. Callers get the bytes of the
//! two files that are wanted, and choose where to put them.

use super::{ImportError, MAX_BYTES, damaged, refused};
use crate::project::{cleaned, plain_name, quoted};
use std::cell::Cell;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::rc::Rc;
use zip::ZipArchive;
use zip::read::ZipFile;

/// Tracker's own have about ten files. Teachers may add worksheets.
const MOST_FILES: usize = 1000;

/// Unpacked bytes of all files together: an hour of video from a phone.
const MOST_BYTES: u64 = 8 << 30;

/// How many times smaller than its contents a file in the zip can be. XML shrinks
/// about 25 times and video hardly at all.
const MOST_SHRUNK: u64 = 200;

/// A file this small does no harm, however much it shrank.
const SMALL: u64 = 1 << 20;

/// Bytes to read before the list of files is known. A list with [`MOST_FILES`] fits
/// in far less.
const LIST_BYTES: u64 = 16 << 20;

/// Endings of files that hold a whole video.
const VIDEOS: [&str; 14] = [
    "mp4", "mov", "m4v", "avi", "mkv", "webm", "wmv", "flv", "mpg", "mpeg", "ogv", "3gp", "mts",
    "gif",
];

/// An open `.trz`.
pub struct Archive<R> {
    zip: ZipArchive<Metered<R>>,
    /// What its reader may still read.
    left: Rc<Cell<u64>>,
    project: usize,
    video: Option<(usize, String)>,
    /// Names of the files that are not used, without their folders, safe to show.
    others: Vec<String>,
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
    pub fn open(mut reader: R) -> Result<Self, ImportError> {
        let length = reader.seek(SeekFrom::End(0))?;
        let left = Rc::new(Cell::new(LIST_BYTES));
        let metered = Metered {
            inner: reader,
            left: Rc::clone(&left),
        };
        // The details of what is wrong are of no use to most people.
        let zip = ZipArchive::new(metered)
            .map_err(|_| damaged("Its list of files cannot be read. Get a new copy of it."))?;
        left.set(u64::MAX);
        let names = names(&zip, length)?;
        let project = project(&names)?;
        let video = video(&names, &names[project])?;
        let is_used = |n: usize| n == project || video.as_ref().is_some_and(|(v, _)| n == *v);
        let others = (0..names.len()).filter(|n| !is_used(*n) && !names[*n].ends_with('/'));
        let others = others
            .map(|n| quoted(&cleaned(split(&names[n]).1)))
            .collect();
        Ok(Self {
            zip,
            left,
            project,
            video,
            others,
        })
    }

    /// The bytes of its `.trk`, for [`read`](super::read).
    pub fn project(&mut self) -> Result<Vec<u8>, ImportError> {
        let mut bytes = Vec::new();
        let file = unpack(&mut self.zip, self.project)?;
        // One more than is allowed, so that `read` sees that it is too large.
        let read = file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes);
        read.map_err(|_| broken())?;
        Ok(bytes)
    }

    /// What its video is called, if it has one. It is a plain name, without a folder.
    pub fn video_name(&self) -> Option<&str> {
        self.video.as_ref().map(|(_, name)| name.as_str())
    }

    /// What is in it besides its project and video, in words, if there is anything.
    pub fn left_out(&self) -> Option<String> {
        let count = self.others.len();
        (count > 0).then(|| {
            let names = super::named(&self.others.iter().cloned().collect());
            let files = super::counted(count, "other file");
            format!("{files} in the zip: {names}. Unzip it yourself if you need more from it.")
        })
    }

    /// Copy its video out, if it has one. After an error, what was written is no use.
    pub fn copy_video(&mut self, to: &mut impl Write) -> Result<(), ImportError> {
        let Some((index, _)) = self.video else {
            return Ok(());
        };
        self.left.set(u64::MAX);
        let mut file = unpack(&mut self.zip, index)?;
        // The list can be wrong about sizes, so count what is really read and written.
        let (size, mut written, mut buffer) = (file.size(), 0, vec![0; 1 << 16]);
        loop {
            let read = file.read(&mut buffer).map_err(|_| broken())?;
            if read == 0 {
                break;
            }
            written += read as u64;
            if written > size {
                return Err(broken());
            }
            check_shrunk(written, u64::MAX - self.left.get())?;
            to.write_all(&buffer[..read])?;
        }
        if written < size {
            return Err(broken());
        }
        Ok(())
    }
}

fn broken() -> ImportError {
    damaged("A file in it cannot be unpacked. Get a new copy of it.")
}

fn unpack<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    index: usize,
) -> Result<ZipFile<'_, R>, ImportError> {
    zip.by_index(index).map_err(|_| broken())
}

/// The names of all files, if none could do harm. One that could says enough about
/// who made the zip to leave the others alone too.
fn names<R: Read + Seek>(zip: &ZipArchive<R>, length: u64) -> Result<Vec<String>, ImportError> {
    if zip.len() > MOST_FILES {
        return Err(refused("It has far more files in it than Tracker's do."));
    }
    if zip.has_duplicate_names() {
        return Err(refused("Two files in it have the same name."));
    }
    let (mut names, mut total, mut packed) = (Vec::new(), 0_u64, 0_u64);
    for index in 0..zip.len() {
        let file = zip.by_index_data(index).map_err(|_| broken())?;
        let name = file.name().map_err(|_| broken())?;
        if leads_out(&name) {
            return Err(refused("A file in it would be put outside its own folder."));
        }
        if file.is_symlink() {
            return Err(refused("It has a link to another place in it."));
        }
        if file.encrypted() {
            return Err(refused(
                "A file in it is locked with a password. Unzip it yourself first.",
            ));
        }
        check_shrunk(file.size(), file.compressed_size())?;
        total = total.saturating_add(file.size());
        packed = packed.saturating_add(file.compressed_size());
        names.push(name.into_owned());
    }
    // Otherwise a false size could hide how much a file shrank.
    if packed > length {
        return Err(refused(
            "The files in it claim to be larger than all of it.",
        ));
    }
    if total > MOST_BYTES {
        return Err(refused("It unpacks to more than 8 GB."));
    }
    Ok(names)
}

fn check_shrunk(size: u64, packed: u64) -> Result<(), ImportError> {
    if size > SMALL && size > packed.saturating_mul(MOST_SHRUNK) {
        return Err(refused("A file in it unpacks to far more than its size."));
    }
    Ok(())
}

/// Whether a name could be read as a place outside its folder, on any system. Parts
/// that cancel out are refused as well, since no honest zip has them.
///
/// `ZipFile::enclosed_name` is no use here: on Windows it also refuses names that are
/// only too long or odd for Windows, and no file is written by the name it has.
fn leads_out(name: &str) -> bool {
    let is_out = |part: &str| part == ".." || part.as_bytes().get(1) == Some(&b':');
    name.starts_with('/') || name.contains('\\') || name.split('/').any(is_out)
}

/// The folder a file is in, with its slash, and its name.
fn split(path: &str) -> (&str, &str) {
    path.split_at(path.rfind('/').map_or(0, |slash| slash + 1))
}

/// Whether a file ends like this. Macs add hidden files with the same endings.
fn ends(path: &str, endings: &[&str]) -> bool {
    let (_, name) = split(path);
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    let is_wanted = |ending: &str| endings.iter().any(|e| ending.eq_ignore_ascii_case(e));
    !name.starts_with('.') && ending.is_some_and(is_wanted)
}

fn project(names: &[String]) -> Result<usize, ImportError> {
    let found: Vec<usize> = (0..names.len())
        .filter(|n| ends(&names[*n], &["trk"]))
        .collect();
    match found[..] {
        [] => Err(damaged("There is no .trk file in it.")),
        [one] => Ok(one),
        _ => Err(ImportError::Several(format!(
            "This file has several projects in it: {}. Unzip it, and open one of them.",
            list(names, &found)
        ))),
    }
}

/// The video beside a project, going by where it is and not by what the project says.
fn video(names: &[String], project: &str) -> Result<Option<(usize, String)>, ImportError> {
    let folder = format!("{}videos/", split(project).0);
    let is_video = |n: &usize| split(&names[*n]).0 == folder && ends(&names[*n], &VIDEOS);
    let found: Vec<usize> = (0..names.len()).filter(is_video).collect();
    match found[..] {
        [] => Ok(None),
        [one] => match plain_name(&names[one]) {
            Some(name) => Ok(Some((one, cleaned(name)))),
            None => Err(refused("Its video has a name that cannot be used here.")),
        },
        _ => Err(ImportError::Several(format!(
            "This file has several videos in it: {}. Unzip it, and choose one of them.",
            list(names, &found)
        ))),
    }
}

fn list(names: &[String], found: &[usize]) -> String {
    let names = found.iter().map(|n| quoted(&cleaned(split(&names[*n]).1)));
    super::named(&names.collect())
}
