//! Pictures that cannot be decoded are counted, not passed over in silence.

use std::path::PathBuf;
use std::process::Command;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Picture, Video, encode, find_ffmpeg};

const COUNT: usize = 30;

/// Thirty pictures at 30 a second, with the ones given wiped out in the file.
fn motion_jpeg(wiped: &[usize]) -> PathBuf {
    let folder = std::env::temp_dir();
    let path = |name: &str| folder.join(format!("tracker-{}-{name}", std::process::id()));
    let (source, file) = (path("damage.mkv"), path("damage.avi"));
    let pictures = (0..COUNT).map(|_| Yuv::new(64, 48, vec![90; Yuv::byte_len(64, 48)]).unwrap());
    encode(&source, 30.0, Codec::Lossless, None, pictures).unwrap();
    let made = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(&source)
        .args(["-c:v", "mjpeg", "-r", "30"])
        .arg(&file)
        .status()
        .unwrap();
    assert!(made.success());
    let mut data = std::fs::read(&file).unwrap();
    // Each picture follows this name and four bytes of length. The index at the end
    // of the file repeats the names.
    let pictures = data.windows(4).position(|name| name == b"movi").unwrap();
    let starts: Vec<usize> = (pictures..data.len())
        .filter(|&i| data[i..].starts_with(b"00dc"))
        .collect();
    assert_eq!(starts.len(), 2 * COUNT);
    for &n in wiped {
        let start = starts[n] + 8;
        let length = u32::from_le_bytes(data[start - 4..start].try_into().unwrap());
        data[start..start + length as usize].fill(0);
    }
    std::fs::write(&file, data).unwrap();
    std::fs::remove_file(&source).unwrap();
    file
}

#[test]
fn pictures_that_cannot_be_decoded_are_counted() {
    let file = motion_jpeg(&[7, 20, 21, COUNT - 1]);
    let video = Video::open(&file).unwrap();
    assert_eq!(video.frame_count(), COUNT);
    let read = |start: usize| {
        let mut frames = video.frames(start, Picture::Yuv).unwrap();
        let mut seen = Vec::new();
        for frame in frames.by_ref() {
            let frame = frame.unwrap();
            assert!((frame.time - frame.index as f64 / 30.0).abs() < 1e-6);
            seen.push(frame.index);
        }
        (seen, frames.missing(), frames.note())
    };
    let left = |from: usize| -> Vec<usize> {
        let lost = |n: &usize| [7, 20, 21, COUNT - 1].contains(n);
        (from..COUNT).filter(|n| !lost(n)).collect()
    };
    let note = |n: usize| Some(format!("{n} pictures could not be read and were skipped."));
    assert_eq!(read(0), (left(0), 4, note(4)));
    // From a damaged one, and from after it.
    assert_eq!(read(20), (left(20), 3, note(3)));
    let one = "1 picture could not be read and was skipped.";
    assert_eq!(read(22), (left(22), 1, Some(one.into())));
    std::fs::remove_file(&file).unwrap();
}
