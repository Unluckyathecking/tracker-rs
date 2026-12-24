//! The right frame at the right time from awkward kinds of file.

use std::path::{Path, PathBuf};
use std::process::Command;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Picture, Video, encode, find_ffmpeg};

const WIDTH: usize = 64;
const HEIGHT: usize = 48;
const COUNT: usize = 60;

struct Clip(PathBuf);

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn clip(name: &str) -> Clip {
    Clip(std::env::temp_dir().join(format!("tracker-{}-{name}", std::process::id())))
}

fn grey(n: usize) -> u8 {
    (20 + 3 * n) as u8
}

/// Sixty flat pictures at 30 a second, each as bright as its number.
fn source(name: &str) -> Clip {
    let file = clip(name);
    let pictures = (0..COUNT).map(|n| {
        let mut data = vec![128; Yuv::byte_len(WIDTH, HEIGHT)];
        data[..WIDTH * HEIGHT].fill(grey(n));
        Yuv::new(WIDTH, HEIGHT, data).unwrap()
    });
    encode(&file.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    file
}

fn convert(before: &[&str], from: &Path, after: &[&str], name: &str) -> Clip {
    let file = clip(name);
    let made = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-nostdin", "-y"])
        .args(before)
        .arg("-i")
        .arg(from)
        .args(after)
        .arg(&file.0)
        .status()
        .unwrap();
    assert!(made.success());
    file
}

/// Whichever frame we start from, its number, time and picture agree.
fn check(file: &Clip, first_shown: usize) {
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

/// Good quality, with a whole picture only once in thirty. Left to itself the
/// encoder stores each of these flat pictures whole, and seeking is then trivial.
const FINE: [&str; 6] = ["-q:v", "2", "-g", "30", "-sc_threshold", "1000000000"];

#[test]
fn a_plain_clip_with_few_whole_pictures() {
    let from = source("plain-source.mkv");
    let codec = ["-c:v", "mpeg4", "-r", "30", "-bf", "2"];
    check(
        &convert(&[], &from.0, &[&codec[..], &FINE].concat(), "plain.mp4"),
        0,
    );
}

#[test]
fn a_stream_that_does_not_start_at_zero() {
    let from = source("ts-source.mkv");
    let codec = ["-c:v", "mpeg2video", "-bf", "2", "-muxdelay", "0.7"];
    check(
        &convert(&[], &from.0, &[&codec[..], &FINE].concat(), "late.ts"),
        0,
    );
}

#[test]
fn an_avi_whose_clock_ticks_once_a_frame() {
    let from = source("avi-source.mkv");
    let codec = ["-c:v", "mpeg4", "-r", "30"];
    check(
        &convert(&[], &from.0, &[&codec[..], &FINE].concat(), "coarse.avi"),
        0,
    );
}

#[test]
fn an_avi_with_frames_stored_out_of_order() {
    let from = source("b-source.mkv");
    let codec = ["-c:v", "mpeg4", "-r", "30", "-bf", "2"];
    check(
        &convert(&[], &from.0, &[&codec[..], &FINE].concat(), "reordered.avi"),
        0,
    );
}

#[test]
fn a_trimmed_clip_that_still_holds_the_frames_cut_off() {
    let from = source("trim-source.mkv");
    let codec = ["-c:v", "mpeg4", "-r", "30"];
    let whole = convert(&[], &from.0, &[&codec[..], &FINE].concat(), "whole.mp4");
    let trimmed = convert(&["-ss", "0.7"], &whole.0, &["-c", "copy"], "trimmed.mp4");
    check(&trimmed, 21);
}

/// Cut where a whole picture is stored. The two stored after it but shown before it need
/// pictures left in the other piece, so nobody can decode them.
#[test]
fn a_clip_cut_from_a_longer_one() {
    let from = source("cut-source.mkv");
    let codec = ["-c:v", "mpeg2video", "-r", "30", "-bf", "2"];
    let whole = convert(&[], &from.0, &[&codec[..], &FINE].concat(), "uncut.mkv");
    let cut = ["-c", "copy", "-f", "segment", "-segment_times", "0.7"];
    convert(&[], &whole.0, &cut, "cut-%d.mkv");
    let [_first, second] = [0, 1].map(|n| clip(&format!("cut-{n}.mkv")));
    let video = Video::open(&second.0).unwrap();
    let frame = video.frames(0, Picture::Yuv).unwrap().next().unwrap();
    let shade = frame.unwrap().data[WIDTH * HEIGHT / 2 + WIDTH / 2];
    let begins = (usize::from(shade) - 20 + 1) / 3;
    assert!((21..COUNT - 2).contains(&begins), "begins at {begins}");
    check(&second, begins);
}

/// Change an MP4's track header to show the picture on its side, as phones do.
/// Versions of ffmpeg differ in how they are asked to do this.
fn quarter_turn(mut file: Vec<u8>) -> Vec<u8> {
    const UPRIGHT: [i32; 5] = [0x1_0000, 0, 0, 0, 0x1_0000];
    const ON_ITS_SIDE: [i32; 5] = [0, 0x1_0000, 0, -0x1_0000, 0];
    let bytes = |matrix: [i32; 5]| matrix.map(i32::to_be_bytes).concat();
    let find = |file: &[u8], what: &[u8]| file.windows(what.len()).position(|w| w == what);
    let header = find(&file, b"tkhd").unwrap();
    let matrix = header + find(&file[header..], &bytes(UPRIGHT)).unwrap();
    file[matrix..matrix + 20].copy_from_slice(&bytes(ON_ITS_SIDE));
    file
}

#[test]
fn a_clip_filmed_with_the_phone_on_its_side() {
    let from = source("side-source.mkv");
    let corner = "drawbox=w=16:h=16:color=white:t=fill";
    let codec = ["-c:v", "mpeg4", "-r", "30", "-vf", corner];
    let flat = convert(&[], &from.0, &[&codec[..], &FINE].concat(), "flat.mp4");
    let turned = clip("turned.mp4");
    std::fs::write(&turned.0, quarter_turn(std::fs::read(&flat.0).unwrap())).unwrap();
    let video = Video::open(&turned.0).unwrap();
    assert_eq!((video.width, video.height), (HEIGHT, WIDTH));
    let frame = video
        .frames(5, Picture::Yuv)
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!((frame.width, frame.height), (HEIGHT, WIDTH));
    // A quarter turn clockwise takes the marked top left corner to the top right.
    assert!(frame.data[HEIGHT - 5] > 200);
    assert!(frame.data[0].abs_diff(grey(5)) <= 2);
    assert!(frame.data[(WIDTH - 1) * HEIGHT].abs_diff(grey(5)) <= 2);
}

/// MPEG-TS seeks can land between whole pictures, and ffmpeg 6 then fills in the
/// missing HEVC references with grey and carries on.
#[test]
fn an_hevc_stream_joined_between_whole_pictures() {
    let from = source("hevc-source.mkv");
    let x265 = "keyint=60:min-keyint=60:scenecut=0:log-level=error";
    let encoders = [
        ["-c:v", "libx265", "-x265-params", x265],
        ["-c:v", "libkvazaar", "-kvazaar-params", "period=64"],
    ];
    let usable = Command::new(find_ffmpeg().unwrap())
        .args(["-hide_banner", "-encoders"])
        .output()
        .unwrap();
    let usable = String::from_utf8_lossy(&usable.stdout).into_owned();
    let encoder = encoders.iter().find(|e| usable.contains(e[1]));
    let encoder = encoder.expect("this test needs an ffmpeg that can write HEVC");
    let quality = ["-b:v", "2M"];
    check(
        &convert(&[], &from.0, &[&encoder[..], &quality].concat(), "hevc.ts"),
        0,
    );
}
