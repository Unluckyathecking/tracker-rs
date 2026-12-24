//! Pictures that cannot be decoded are counted, not passed over in silence, and those
//! never meant to be shown are not.

mod made;

use made::{Clip, clip, convert, ready_made};
use std::process::Command;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Picture, Video, VideoError, encode, find_ffmpeg};

const COUNT: usize = 30;

/// Thirty pictures at 30 a second, with the ones given wiped out in the file.
fn motion_jpeg(wiped: &[usize]) -> Clip {
    let source = clip("damage-source.mkv");
    let pictures = (0..COUNT).map(|_| Yuv::new(64, 48, vec![90; Yuv::byte_len(64, 48)]).unwrap());
    encode(&source.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    let codec = ["-c:v", "mjpeg", "-r", "30"];
    let file = convert(&[], &source.0, &codec, "damage.avi");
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
    let file = motion_jpeg(&[7, 20, 21, COUNT - 1]);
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

/// A square that moves a pixel a frame over a pattern that stays.
fn busy(n: usize, width: usize, height: usize) -> Yuv {
    let mut data = vec![128; Yuv::byte_len(width, height)];
    for (i, shade) in data[..width * height].iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        let inside = (n..n + 8).contains(&x) && (20..28).contains(&y);
        *shade = if inside {
            230
        } else {
            (40 + (x * 37 + y * 59 + x * y * 7) % 90) as u8
        };
    }
    Yuv::new(width, height, data).unwrap()
}

fn busy_clip(name: &str, count: usize, width: usize, height: usize) -> Clip {
    let file = clip(name);
    let pictures = (0..count).map(|n| busy(n, width, height));
    encode(&file.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    file
}

/// Which of the first `count` busy pictures this one is most like.
fn most_like(data: &[u8], count: usize) -> usize {
    let differs = |n: &usize| -> u64 {
        let other = busy(*n, 64, 48).data;
        let pairs = data.iter().zip(&other);
        pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum()
    };
    (0..count).min_by_key(differs).unwrap()
}

/// In two passes this encoder adds pictures that are never shown. On a coarse clock
/// each has the time of one that is, and on a fine clock a time of its own.
#[test]
fn pictures_an_encoder_hid_are_not_missing() {
    const COUNT: usize = 50;
    let from = busy_clip("busy-source.mkv", COUNT, 64, 48);
    for (clock, name) in [("1:30", "coarse.webm"), ("1:1000", "fine.webm")] {
        let log = clip(&format!("{name}-pass"));
        let log = log.0.to_str().unwrap();
        let pass = |number| {
            let hide = ["-auto-alt-ref", "1", "-lag-in-frames", "16", "-g", "120"];
            let codec = ["-c:v", "libvpx", "-b:v", "1M", "-enc_time_base", clock];
            [&codec[..], &hide, &["-passlogfile", log, "-pass", number]].concat()
        };
        if ready_made().is_none() {
            let first = Command::new(find_ffmpeg().unwrap())
                .args(["-loglevel", "error", "-nostdin", "-i"])
                .arg(&from.0)
                .args(pass("1"))
                .args(["-f", "null", "-"])
                .status();
            assert!(first.unwrap().success());
        }
        let file = convert(&[], &from.0, &pass("2"), name);
        let _ = std::fs::remove_file(format!("{log}-0.log"));

        let listing = Command::new(find_ffmpeg().unwrap())
            .args(["-loglevel", "error", "-nostdin", "-i"])
            .arg(&file.0)
            .args(["-c", "copy", "-f", "framecrc", "-"])
            .output()
            .unwrap();
        let listing = String::from_utf8(listing.stdout).unwrap();
        let packets = listing.lines().filter(|l| !l.starts_with('#')).count();
        assert!(packets > COUNT, "{name}: the encoder hid nothing");

        let video = Video::open(&file.0).unwrap();
        assert_eq!(video.frame_count(), COUNT, "{name}");
        for start in [0, 17, COUNT - 1] {
            let mut frames = video.frames(start, Picture::Yuv).unwrap();
            for n in start..COUNT {
                let frame = frames.next().unwrap().unwrap();
                assert_eq!(frame.index, n, "{name} from {start}");
                assert!((frame.time - n as f64 / 30.0).abs() < 0.0011);
                assert_eq!(most_like(&frame.data, COUNT), n, "{name} from {start}");
            }
            assert!(frames.next().is_none());
            assert_eq!(frames.note(), None, "{name} from {start}");
        }
    }
}

/// Two recordings of different sizes in one file, the second going on from the first.
#[test]
fn a_video_that_fails_part_way_gives_what_came_before() {
    let codec = ["-c:v", "mpeg2video", "-q:v", "2", "-output_ts_offset"];
    let part = |name: &str, width, height, offset| {
        let from = busy_clip(&format!("{name}.mkv"), COUNT, width, height);
        let more = [&codec[..], &[offset]].concat();
        let file = convert(&[], &from.0, &more, &format!("{name}.ts"));
        std::fs::read(&file.0).unwrap()
    };
    let joined = [part("small", 64, 48, "0"), part("large", 96, 64, "1")].concat();
    let file = clip("joined.ts");
    std::fs::write(&file.0, joined).unwrap();
    let video = Video::open(&file.0).unwrap();
    assert_eq!(video.frame_count(), 2 * COUNT);
    let mut frames = video.frames(0, Picture::Yuv).unwrap();
    for n in 0..COUNT {
        let frame = frames.next().unwrap().unwrap();
        assert_eq!((frame.index, most_like(&frame.data, COUNT)), (n, n));
    }
    let Some(Err(VideoError::Stopped(why))) = frames.next() else {
        panic!("it went on");
    };
    assert!(why.contains("changes size"), "{why}");
    // The reason has been given, so the rest are not said to be unreadable too.
    assert!(frames.next().is_none());
    assert_eq!(frames.note(), None);
}
