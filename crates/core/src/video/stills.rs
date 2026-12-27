//! Decodes pictures that are each in a file of their own.
//!
//! ffmpeg never sees a name or a folder, only the contents of one file after another in
//! the simplest Matroska file. So no name can mean something else to it, and a damaged
//! picture leaves a gap where it was and does not move the others.

use super::decode::{EXACT, Stream, colour_matrix, fed};
use super::head::{Head, Kind};
use super::program::command_for_pictures;
use super::timed::{Bare, before, beginning};
use super::{Frame, Frames, Picture, Ratio, Source, Times, Video, VideoError};
use resvg::tiny_skia::Pixmap;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Picture files in order, all of which begin with the same head.
#[derive(Debug)]
pub struct Stills {
    pub files: Arc<[PathBuf]>,
    pub head: Head,
}

/// Larger files are passed over. This is four bytes for every colour of the most pixels.
const MOST_BYTES: u64 = 1 << 30;

/// ffmpeg tells the pictures apart by these times, in milliseconds.
const CLOCK: Ratio = Ratio {
    top: 1,
    bottom: 1000,
};

impl Source for Stills {
    fn frames(&self, video: &Video, start: usize, picture: Picture) -> Result<Frames, VideoError> {
        let count = i64::try_from(self.files.len()).unwrap_or(i64::MAX);
        let clock = Times::new(CLOCK, (0..count).collect())
            .ok_or_else(|| VideoError::Pictures("There are no pictures.".into()))?;
        let size = (video.width, video.height);
        let counted = Video::new(video.path.clone(), size, clock, Arc::new(Nothing));
        let command = command_for_pictures(decoder(self.head.kind))?;
        let (files, head) = (self.files.clone(), self.head);
        let feed = move |stdin| {
            // This only fails once ffmpeg has gone, and that is told by its own end.
            let _ = write(stdin, &files, start, head);
        };
        let stream: Stream = fed(command, &counted, picture, &upright(head, size), feed)?;
        let video = video.clone();
        Ok(Frames::new(stream.map(move |frame| {
            frame.map(|frame| Frame {
                time: video.time(frame.index),
                ..frame
            })
        })))
    }
}

/// For a clip that only counts.
#[derive(Debug)]
struct Nothing;

impl Source for Nothing {
    fn frames(&self, _: &Video, _: usize, _: Picture) -> Result<Frames, VideoError> {
        Ok(Frames::new(std::iter::empty()))
    }
}

/// `None` if the program decodes them itself.
fn decoder(kind: Kind) -> Option<&'static str> {
    match kind {
        // The ffmpeg that we ship cannot read these.
        Kind::Png => None,
        Kind::Jpeg => Some("mjpeg"),
        Kind::Bmp => Some("bmp"),
        Kind::Tiff => Some("tiff"),
    }
}

/// Turn the pictures upright, and give them the colours that a video of this size has.
fn upright(head: Head, (width, height): (usize, usize)) -> String {
    let turn = match head.turn {
        2 => "hflip,",
        3 => "hflip,vflip,",
        4 => "vflip,",
        5 => "transpose=0,",
        6 => "transpose=1,",
        7 => "transpose=3,",
        8 => "transpose=2,",
        _ => "",
    };
    let matrix = colour_matrix(width, height);
    format!("{turn}scale=out_color_matrix={matrix}:out_range=tv:flags={EXACT},format=yuv420p")
}

fn write(mut to: impl Write, files: &[PathBuf], start: usize, head: Head) -> io::Result<()> {
    let bare = match decoder(head.kind) {
        None => Bare::Rgba,
        Some(_) => Bare::Files,
    };
    to.write_all(&beginning(head.size, bare, 1_000_000))?;
    for (index, file) in files.iter().enumerate().skip(start) {
        // It may have changed or gone since the clip was opened. Then it is missing.
        if let Some(data) = contents(file, head) {
            to.write_all(&before(index as u64, 1, data.len()))?;
            to.write_all(&data)?;
        }
    }
    Ok(())
}

/// What ffmpeg is to read for a picture. `None` if there is no such picture.
fn contents(path: &Path, head: Head) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    if Head::read(&mut file).ok()? != head {
        return None;
    }
    file.rewind().ok()?;
    let mut data = Vec::new();
    let read = file.take(MOST_BYTES + 1).read_to_end(&mut data).ok()?;
    if read as u64 > MOST_BYTES {
        return None;
    }
    if decoder(head.kind).is_some() {
        return Some(data);
    }
    let picture = Pixmap::decode_png(&data).ok()?;
    let size = (picture.width() as usize, picture.height() as usize);
    (size == head.size).then(|| picture.take())
}
