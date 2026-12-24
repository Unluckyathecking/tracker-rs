//! Clips whose pictures are each as bright as their number.

use crate::made::{Clip, clip};
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Picture, Video, encode};

pub const WIDTH: usize = 64;
pub const HEIGHT: usize = 48;
pub const COUNT: usize = 60;

pub fn grey(n: usize) -> u8 {
    (20 + 3 * n) as u8
}

/// Sixty flat pictures at 30 a second, each as bright as its number.
pub fn source(name: &str) -> Clip {
    let file = clip(name);
    let pictures = (0..COUNT).map(|n| {
        let mut data = vec![128; Yuv::byte_len(WIDTH, HEIGHT)];
        data[..WIDTH * HEIGHT].fill(grey(n));
        Yuv::new(WIDTH, HEIGHT, data).unwrap()
    });
    encode(&file.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    file
}

/// Good quality, with a whole picture only once in thirty. Left to itself the
/// encoder stores each of these flat pictures whole, and seeking is then trivial.
pub const FINE: [&str; 6] = ["-q:v", "2", "-g", "30", "-sc_threshold", "1000000000"];

/// Whichever frame we start from, its number, time and picture agree.
pub fn check(file: &Clip, first_shown: usize) {
    let video = Video::open(&file.0).unwrap();
    let count = COUNT - first_shown;
    assert_eq!(video.frame_count(), count);
    for start in (0..count).step_by(3).chain([1, count - 2, count - 1]) {
        let mut frames = video.frames(start, Picture::Yuv).unwrap();
        for index in start..(start + 2).min(count) {
            let frame = frames.next().unwrap().unwrap();
            assert_eq!(frame.index, index, "from {start}");
            let seen = frame.data[WIDTH * HEIGHT / 2 + WIDTH / 2];
            let expected = grey(index + first_shown);
            assert!(
                seen.abs_diff(expected) <= 1,
                "{index} shows {seen}, not {expected}"
            );
            let time = index as f64 / 30.0;
            assert!(
                (frame.time - time).abs() < 0.0011,
                "{index} at {}",
                frame.time
            );
            assert!((video.time(index) - time).abs() < 0.0011);
        }
    }
    let all = video.frames(0, Picture::Yuv).unwrap();
    assert_eq!(all.map(Result::unwrap).count(), count);
}
