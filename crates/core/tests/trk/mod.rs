//! A small file like those that Tracker writes, made by hand, and a video for it. And
//! one that Tracker wrote.

use std::sync::Arc;
use tracker_core::video::{Frames, Picture, Ratio, Source, Times, Video, VideoError};

pub const FRAMES: usize = 60;

/// Two point masses on a clip of 640 x 480 pixels at 30 frames a second. Two metres
/// are 200 pixels, and the axes cross 50 pixels from the left and 430 from the top.
pub const TRK: &str = include_str!("throw.trk");

/// Saved by Tracker 6.3.5 itself, with a video drawn for this test: 20 frames of 640 x
/// 480 pixels, 25 a second. It has one point mass, a calibration stick of 2.5 m, and
/// axes that were moved and tilted by 12 degrees.
///
/// The web page and small picture that Tracker adds were taken out of the zip.
#[allow(dead_code, reason = "Not every test uses it.")]
pub const SAVED: &[u8] = include_bytes!("saved.trz");

/// The file with one of its texts changed everywhere.
pub fn changed(from: &str, to: &str) -> String {
    let changed = TRK.replace(from, to);
    assert_ne!(changed, TRK, "{from}");
    changed
}

#[derive(Debug)]
struct NoPictures;

impl Source for NoPictures {
    fn frames(&self, _: &Video, _: usize, _: Picture) -> Result<Frames, VideoError> {
        Err(VideoError::Unreadable("It is made up.".into()))
    }
}

/// A clip with `rate` frames a second.
pub fn video(size: (usize, usize), frames: usize, rate: i64) -> Video {
    let base = Ratio {
        top: 1,
        bottom: rate,
    };
    let times = Times::new(base, (0..frames as i64).collect()).unwrap();
    Video::new("given.mp4".into(), size, times, Arc::new(NoPictures))
}
