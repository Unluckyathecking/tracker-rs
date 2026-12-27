//! Writing pictures that each have a time of their own.
//!
//! ffmpeg takes bare pictures only at an even rate. A Matroska file can hold bare
//! pictures with a time each, so they are handed over inside the simplest one.

use super::decode::{EXACT, colour_matrix};
use super::encode::feed;
use super::{VideoError, program, run::Stop};
use std::path::Path;
use std::process::Stdio;

/// A picture in RGBA.
#[derive(Clone, Debug, PartialEq)]
pub struct Timed {
    /// Seconds from the first picture.
    pub time: f64,
    /// Seconds until the next one is shown.
    pub length: f64,
    pub data: Vec<u8>,
}

/// Write an MP4 of pictures in order, all of the size given, which has to be even each
/// way. Times are kept to a 60 000th of a second.
///
/// If one of the pictures is an error, that is what this returns. Then, or if it is
/// stopped, part of a file may be left.
pub fn encode_timed(
    path: &Path,
    (width, height): (usize, usize),
    pictures: impl IntoIterator<Item = Result<Timed, VideoError>>,
    stop: &Stop,
) -> Result<(), VideoError> {
    stop.check()?;
    let matrix = colour_matrix(width, height);
    let filter =
        format!("scale=out_color_matrix={matrix}:out_range=tv:flags={EXACT},format=yuv420p");
    let mut command = program::command()?;
    command.args(["-loglevel", "error", "-y", "-f", "matroska", "-i", "pipe:0"]);
    program::every_frame_once(&mut command, stop)?;
    command
        .args(["-vf", &filter, "-colorspace", matrix, "-color_range", "tv"])
        // Every ffmpeg can write this, and it cannot count in units finer than 1/65535 s.
        .args(["-c:v", "mpeg4", "-q:v", "3", "-enc_time_base", "1:60000"])
        // So that it can begin to play before all of it has been fetched.
        .args(["-f", "mp4", "-movflags", "+faststart"])
        .arg(std::path::absolute(path)?)
        .stdin(Stdio::piped());
    let mut failed = None;
    let pictures = pictures.into_iter().map_while(|picture| {
        picture
            .map_err(|why| failed = Some(why))
            .ok()
            .map(|picture| {
                let (time, length) = (millionths(picture.time), millionths(picture.length));
                [before(time, length, picture.data.len()), picture.data]
            })
    });
    let pieces =
        std::iter::once(beginning((width, height), Bare::Rgba, 1000)).chain(pictures.flatten());
    let fed = feed(&mut command, pieces, stop);
    failed.map_or(fed, Err)
}

fn millionths(seconds: f64) -> u64 {
    (seconds * 1e6).round() as u64
}

/// What the pictures in the file are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bare {
    /// Four bytes to a pixel.
    Rgba,
    /// Whole files of some other kind. ffmpeg has to be told which.
    Files,
}

/// Everything in the file up to the first picture. `unit` is how many nanoseconds the
/// times count in.
pub(super) fn beginning((width, height): (usize, usize), bare: Bare, unit: u64) -> Vec<u8> {
    const TO_THE_END: [u8; 8] = [0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
    let header = [
        number(0x4286, 1),
        number(0x42f7, 1),
        number(0x42f2, 4),
        number(0x42f3, 8),
        element(0x4282, b"matroska"),
        number(0x4287, 2),
        number(0x4285, 2),
    ];
    let about = [
        number(0x2a_d7b1, unit),
        element(0x4d80, b"-"),
        element(0x5741, b"-"),
    ];
    let (codec, colours): (&[u8], _) = match bare {
        Bare::Rgba => (b"V_UNCOMPRESSED", element(0x2e_b524, b"RGBA")),
        Bare::Files => (b"V_MJPEG", Vec::new()),
    };
    let picture = [
        number(0xb0, width as u64),
        number(0xba, height as u64),
        colours,
    ];
    let track = [
        number(0xd7, 1),
        number(0x73c5, 1),
        // A video track, with one picture to a block.
        number(0x83, 1),
        number(0x9c, 0),
        element(0x86, codec),
        element(0xe0, &picture.concat()),
    ];
    [
        element(0x1a45_dfa3, &header.concat()),
        id(0x1853_8067),
        TO_THE_END.to_vec(),
        element(0x1549_a966, &about.concat()),
        element(0x1654_ae6b, &element(0xae, &track.concat())),
    ]
    .concat()
}

/// What goes before the bytes of a picture, this many: when it is shown, and for how long.
pub(super) fn before(time: u64, length: u64, bytes: usize) -> Vec<u8> {
    // The track's number, no time besides the cluster's, and no flags.
    const BLOCK: [u8; 4] = [0x81, 0, 0, 0];
    let time = number(0xe7, time);
    let length = number(0x9b, length);
    let block = opening(0xa1, BLOCK.len() + bytes);
    let in_group = length.len() + block.len() + BLOCK.len() + bytes;
    let group = opening(0xa0, in_group);
    let cluster = opening(0x1f43_b675, time.len() + group.len() + in_group);
    [cluster, time, group, length, block, BLOCK.to_vec()].concat()
}

fn number(id: u32, value: u64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

fn element(id: u32, body: &[u8]) -> Vec<u8> {
    [&opening(id, body.len()), body].concat()
}

/// The name of an element and its size, always written in eight bytes.
fn opening(id: u32, size: usize) -> Vec<u8> {
    let size = (size as u64) | (1 << 56);
    [self::id(id), size.to_be_bytes().to_vec()].concat()
}

fn id(id: u32) -> Vec<u8> {
    let bytes = id.to_be_bytes().into_iter();
    bytes.skip_while(|byte| *byte == 0).collect()
}
