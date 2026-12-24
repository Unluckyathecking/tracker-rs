//! Real files through a real ffmpeg.

use std::path::PathBuf;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Picture, Video, VideoError, encode};

struct Clip(PathBuf);

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn clip(name: &str) -> Clip {
    Clip(std::env::temp_dir().join(format!("tracker-{}-{name}", std::process::id())))
}

/// Flat pictures that carry their own number as a brightness.
fn numbered(count: u8, width: usize, height: usize) -> Vec<Yuv> {
    (0..count)
        .map(|n| {
            let bytes = Yuv::byte_len(width, height);
            let mut data = vec![128; bytes];
            data[..width * height].fill(number_as_grey(n));
            Yuv::new(width, height, data).unwrap()
        })
        .collect()
}

fn number_as_grey(n: u8) -> u8 {
    20 + 3 * n
}

const UNEVEN: &str = "(N+0.3*sin(N*1.7))/30";

fn uneven(n: usize) -> f64 {
    let n = n as f64;
    (n + 0.3 * (n * 1.7).sin()) / 30.0
}

#[test]
fn pictures_and_uneven_times_survive_exactly() {
    let file = clip("uneven.mkv");
    let sent = numbered(60, 34, 18);
    encode(&file.0, 30.0, Codec::Lossless, Some(UNEVEN), sent.clone()).unwrap();
    let video = Video::open(&file.0).unwrap();
    assert_eq!(
        (video.width, video.height, video.frame_count()),
        (34, 18, 60)
    );
    let got: Vec<_> = video
        .frames(0, Picture::Yuv)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(got.len(), 60);
    for (n, frame) in got.into_iter().enumerate() {
        assert_eq!(frame.index, n);
        // Matroska keeps milliseconds.
        assert!(
            (frame.time - (uneven(n) - uneven(0))).abs() < 0.0011,
            "frame {n} at {}",
            frame.time
        );
        assert!((frame.time - video.time(n)).abs() < 1e-9);
        assert_eq!(frame.into_yuv().unwrap(), sent[n]);
    }
}

#[test]
fn starting_anywhere_gives_that_very_frame() {
    // MPEG-4 keeps whole pictures only now and then, so this has to seek.
    let file = clip("seek.mp4");
    let codec = Codec::Mpeg4 { quality: 2 };
    encode(&file.0, 30.0, codec, Some(UNEVEN), numbered(60, 64, 48)).unwrap();
    let video = Video::open(&file.0).unwrap();
    for start in [0, 1, 7, 12, 13, 31, 59, 400] {
        let mut frames = video.frames(start, Picture::Yuv).unwrap();
        for index in start.min(59)..(start + 3).min(60) {
            let frame = frames.next().unwrap().unwrap();
            assert_eq!(frame.index, index);
            let grey = frame.data[64 * 24 + 32];
            assert!(
                grey.abs_diff(number_as_grey(index as u8)) <= 1,
                "{index} shows {grey}"
            );
        }
    }
}

#[test]
fn pictures_for_showing_are_shrunk_rgba() {
    let file = clip("show.mkv");
    encode(&file.0, 30.0, Codec::Lossless, None, numbered(2, 200, 100)).unwrap();
    let video = Video::open(&file.0).unwrap();
    let picture = Picture::Rgba { max_width: 80 };
    let frame = video.frames(1, picture).unwrap().next().unwrap().unwrap();
    assert_eq!(
        (frame.width, frame.height, frame.data.len()),
        (80, 40, 80 * 40 * 4)
    );
    assert_eq!(frame.data[3], 255);
    assert!((video.rate() - 30.0).abs() < 0.5);
}

#[test]
fn bad_files_are_explained() {
    let missing = Video::open(&std::env::temp_dir().join("no such clip.mp4"));
    assert!(matches!(missing, Err(VideoError::NoFile(_))));
    let file = clip("notes.txt");
    std::fs::write(&file.0, "not a video").unwrap();
    assert!(matches!(
        Video::open(&file.0),
        Err(VideoError::Unreadable(_))
    ));
    let nothing = encode(&file.0, 30.0, Codec::Lossless, None, Vec::new());
    assert!(matches!(nothing, Err(VideoError::Unwritable(_))));
}
