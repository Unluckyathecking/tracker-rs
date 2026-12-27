//! Pictures that cannot be decoded are counted, not passed over in silence.

mod made;

use made::{Clip, clip, convert};
use std::num::NonZeroUsize;
use tracker_core::film::Film;
use tracker_core::image::Yuv;
use tracker_core::project::{self, ClipRange, Project};
use tracker_core::video::{Codec, Picture, Stop, Video, encode};

const COUNT: usize = 30;

fn grey(n: usize) -> u8 {
    (40 + 5 * n) as u8
}

/// Thirty flat pictures at 30 a second, each as bright as its number, with the ones
/// given wiped out in the file.
fn damaged(codec: &[&str], name: &str, wiped: &[usize]) -> Clip {
    let source = clip(&format!("{name}-source.mkv"));
    let pictures = (0..COUNT).map(|n| {
        let mut data = vec![128; Yuv::byte_len(64, 48)];
        data[..64 * 48].fill(grey(n));
        Yuv::new(64, 48, data).unwrap()
    });
    encode(&source.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    let codec = [&["-r", "30", "-c:v"], codec].concat();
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

/// Motion JPEG stores brightness on another scale, so its pictures are not compared.
#[test]
fn pictures_that_cannot_be_decoded_are_counted() {
    let file = damaged(&["mjpeg"], "damage.avi", &[7, 20, 21, COUNT - 1]);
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

    // A film of it leaves them out too, and the others keep their times.
    let film = Film {
        project: Project::new(project::Clip::of(&video)),
        range: ClipRange {
            start: 0,
            end: COUNT - 1,
            step: NonZeroUsize::MIN,
        },
        tracks: Vec::new(),
        ring: [255; 3],
        axes: false,
        words: false,
        drawings: Vec::new(),
    };
    let to = clip("damage-film.mp4");
    let notes = film.write(&video, &to.0, &Stop::default(), |_| {}).unwrap();
    let told = "4 pictures could not be read and are left out. The others keep their times.";
    assert_eq!(notes, [told]);
    let written = Video::open(&to.0).unwrap();
    let times: Vec<f64> = (0..written.frame_count())
        .map(|n| written.time(n))
        .collect();
    let expected: Vec<f64> = left(0).iter().map(|n| video.time(*n)).collect();
    assert_eq!(times.len(), expected.len());
    let same = times
        .iter()
        .zip(&expected)
        .all(|(a, b)| (a - b).abs() < 5e-5);
    assert!(same, "{times:?}");
}

/// VP8 marks pictures that are only there to help decode others. One wiped out can
/// look like those, but it was meant to be seen.
#[test]
fn a_damaged_picture_is_not_taken_for_a_hidden_one() {
    const WIPED: usize = 10;
    // Each is stored whole, so the damage does not spread.
    let codec = ["libvpx", "-b:v", "1M", "-g", "1"];
    let file = damaged(&codec, "damaged-vp8.avi", &[WIPED]);
    let video = Video::open(&file.0).unwrap();
    assert_eq!(video.frame_count(), COUNT);
    for start in [0, WIPED, WIPED + 1] {
        let mut frames = video.frames(start, Picture::Yuv).unwrap();
        for n in (start..COUNT).filter(|&n| n != WIPED) {
            let frame = frames.next().unwrap().unwrap();
            assert_eq!(frame.index, n, "from {start}");
            assert!((frame.time - n as f64 / 30.0).abs() < 1e-6);
            let seen = frame.data[64 * 24 + 32];
            assert!(seen.abs_diff(grey(n)) <= 1, "{n} shows {seen}");
        }
        assert!(frames.next().is_none());
        let note = "1 picture could not be read and was skipped.";
        let note = (start <= WIPED).then(|| note.into());
        assert_eq!(frames.note(), note, "from {start}");
    }
}
