//! Pictures that cannot be decoded are counted, not passed over in silence.

mod made;

use made::{Clip, clip, convert};
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Picture, Video, encode};

const COUNT: usize = 30;

/// Thirty pictures at 30 a second, with the ones given wiped out in the file.
fn motion_jpeg(wiped: &[usize], name: &str) -> Clip {
    let source = clip(&format!("{name}-source.mkv"));
    let pictures = (0..COUNT).map(|_| Yuv::new(64, 48, vec![90; Yuv::byte_len(64, 48)]).unwrap());
    encode(&source.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    let codec = ["-c:v", "mjpeg", "-r", "30"];
    let file = convert(&[], &source.0, &codec, name);
    let mut data = std::fs::read(&file.0).unwrap();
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
    std::fs::write(&file.0, data).unwrap();
    file
}

#[test]
fn pictures_that_cannot_be_decoded_are_counted() {
    let file = motion_jpeg(&[7, 20, 21, COUNT - 1], "damage.avi");
    let video = Video::open(&file.0).unwrap();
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
}

/// Not to be taken for the pictures at the start of a cut clip, which need others that
/// are not in the file.
#[test]
fn a_damaged_start_is_counted_too() {
    let file = motion_jpeg(&[0, 1], "damaged-start.avi");
    let video = Video::open(&file.0).unwrap();
    assert_eq!(video.frame_count(), COUNT);
    let mut frames = video.frames(0, Picture::Yuv).unwrap();
    assert_eq!(frames.next().unwrap().unwrap().index, 2);
    assert_eq!((frames.by_ref().count(), frames.missing()), (COUNT - 3, 2));
}
