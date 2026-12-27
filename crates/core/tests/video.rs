//! Real files through a real ffmpeg.

use std::path::PathBuf;
use std::process::Command;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Picture, Video, VideoError, encode, find_ffmpeg};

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
fn a_playlist_dressed_as_a_video_is_refused() {
    let real = clip("real.mp4");
    let codec = Codec::Mpeg4 { quality: 2 };
    encode(&real.0, 30.0, codec, None, numbered(3, 64, 48)).unwrap();
    assert_eq!(Video::open(&real.0).unwrap().frame_count(), 3);
    let name = real.0.file_name().unwrap().to_str().unwrap();
    let scripts = [
        format!("ffconcat version 1.0\nfile {name}\n"),
        format!("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n{name}\n#EXT-X-ENDLIST\n"),
    ];
    for script in scripts {
        let file = clip("playlist.mp4");
        std::fs::write(&file.0, &script).unwrap();
        let opened = Video::open(&file.0);
        assert!(
            matches!(opened, Err(VideoError::Unreadable(_))),
            "{script} gave {opened:?}"
        );
    }
}

/// One picture, as ffmpeg writes it in the format that the name asks for.
fn still(name: &str, width: usize, height: usize) -> Clip {
    let (clip, file) = (clip(&format!("{name}.mkv")), self::clip(name));
    encode(
        &clip.0,
        25.0,
        Codec::Lossless,
        None,
        numbered(1, width, height),
    )
    .unwrap();
    let done = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-y", "-i"])
        .arg(&clip.0)
        .args(["-frames:v", "1", "-update", "1"])
        .arg(&file.0)
        .status()
        .unwrap();
    assert!(done.success(), "{name}");
    file
}

fn only_picture(file: &Clip) -> (usize, usize) {
    let video = Video::open(&file.0).unwrap();
    assert_eq!((video.frame_count(), video.time(0)), (1, 0.0));
    let frames: Vec<_> = video.frames(0, Picture::Yuv).unwrap().collect();
    assert_eq!(frames.len(), 1);
    let frame = frames.into_iter().next().unwrap().unwrap();
    let there = frame.data[10 * video.width + 10];
    assert!(there.abs_diff(number_as_grey(0)) <= 2, "{there}");
    (video.width, video.height)
}

#[test]
fn a_single_picture_is_a_clip_of_one_frame() {
    for name in ["one.png", "one.JPG", "one.bmp", "one.tif"] {
        assert_eq!(only_picture(&still(name, 64, 48)), (64, 48), "{name}");
    }
}

/// Phones put a small one after the one that is shown.
#[test]
fn only_the_first_picture_in_a_file_counts() {
    let (large, small) = (still("large.jpg", 64, 48), still("small.jpg", 32, 24));
    let both = [&large, &small].map(|file| std::fs::read(&file.0).unwrap());
    std::fs::write(&large.0, both.concat()).unwrap();
    assert_eq!(only_picture(&large), (64, 48));
}

/// ffmpeg would take the name for that of a row of pictures, and open another file.
#[test]
fn a_picture_opens_no_other_file() {
    let first = still("row1.png", 64, 48);
    let name = first.0.to_str().unwrap().replace("row1", "row%d");
    let row = Clip(name.into());
    std::fs::write(&row.0, "no picture").unwrap();
    let opened = Video::open(&row.0);
    assert!(
        matches!(opened, Err(VideoError::Unreadable(_))),
        "{opened:?}"
    );
}

/// A clip whose file claims this pixel shape.
fn shaped(name: &str, shape: &str) -> Clip {
    let file = clip(name);
    let made = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-nostdin", "-y", "-f", "lavfi"])
        .args(["-i", "color=s=64x48:r=30:d=0.1", "-vf"])
        .arg(format!("setsar=sar={shape}:max=100000"))
        .args(["-c:v", "ffv1"])
        .arg(&file.0)
        .status()
        .unwrap();
    assert!(made.success());
    file
}

#[test]
fn pixel_shapes_are_honoured_only_when_plausible() {
    let wide = shaped("wide.mkv", "3/2");
    let video = Video::open(&wide.0).unwrap();
    assert_eq!((video.width, video.height), (96, 48));
    let frame = video
        .frames(0, Picture::Yuv)
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(frame.into_yuv().unwrap().width, 96);
    // Files can carry these. ffmpeg itself drops wilder ones.
    for shape in ["10/1", "1/8"] {
        let opened = Video::open(&shaped("absurd.mkv", shape).0);
        assert!(
            matches!(opened, Err(VideoError::Unreadable(_))),
            "{shape} gave {opened:?}"
        );
    }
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
