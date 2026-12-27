//! Whether two files have the same in them, as a copy of a video has.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;

/// How much to read at a time.
const PIECE: usize = 1 << 20;

/// Whether another file has the same in it as this one. A link never counts, as a project
/// does not follow one to its video. Nor does a file that cannot be read. Gives an error if
/// this one cannot be read, or once `goes_on` says no.
pub fn has_same(this: &Path, other: &Path, goes_on: &dyn Fn() -> bool) -> io::Result<bool> {
    let length = fs::metadata(this)?.len();
    // Opening something like a pipe could wait for ever.
    let about = fs::symlink_metadata(other);
    if !about.is_ok_and(|about| about.is_file() && about.len() == length) {
        return Ok(false);
    }
    let mut this = BufReader::new(File::open(this)?);
    let Ok(other) = File::open(other) else {
        return Ok(false);
    };
    let mut other = BufReader::new(other);
    let (mut here, mut there) = (vec![0; PIECE], vec![0; PIECE]);
    let mut left = length;
    while left > 0 {
        if !goes_on() {
            return Err(io::Error::other("It was stopped."));
        }
        let n = usize::try_from(left).map_or(PIECE, |left| left.min(PIECE));
        this.read_exact(&mut here[..n])?;
        if other.read_exact(&mut there[..n]).is_err() || here[..n] != there[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}
