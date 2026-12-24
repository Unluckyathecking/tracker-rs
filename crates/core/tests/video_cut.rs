//! Clips that have lost their start.

mod made;
mod shades;

use made::{Clip, convert};
use shades::{COUNT, FINE, HEIGHT, WIDTH, check, source};
use tracker_core::video::{Picture, Video};

/// Cut where a whole picture is stored, and check what is left. Some stored after it but
/// shown before it may need pictures left in the other piece, and then nobody can decode
/// them. This says how many of the sixty are gone.
fn cut_from_a_longer_one(name: &str, codec: &[&str], kind: &str) -> usize {
    let from = source(&format!("{name}-source.mkv"));
    let codec = [&["-r", "30", "-c:v"], codec].concat();
    let whole = convert(&[], &from.0, &codec, &format!("{name}-uncut.{kind}"));
    let cut = ["-c", "copy", "-f", "segment", "-segment_times", "0.7"];
    // Named by the time of day, which this name leaves out, so the second replaces the first.
    let one_name = [&cut[..], &["-strftime", "1"]].concat();
    let second = convert(&[], &whole.0, &one_name, &format!("{name}-cut.{kind}"));
    check_the_rest(&second)
}

/// Check a clip that has lost its start, and say how many of the sixty are gone.
fn check_the_rest(clip: &Clip) -> usize {
    let video = Video::open(&clip.0).unwrap();
    let frame = video.frames(0, Picture::Yuv).unwrap().next().unwrap();
    let shade = frame.unwrap().data[WIDTH * HEIGHT / 2 + WIDTH / 2];
    let gone = (usize::from(shade) - 20 + 1) / 3;
    check(clip, gone);
    // None of those is reported as a picture that could not be read.
    let mut frames = video.frames(0, Picture::Yuv).unwrap();
    assert_eq!(frames.by_ref().count(), COUNT - gone);
    assert_eq!(frames.note(), None);
    gone
}

#[test]
fn a_clip_cut_from_a_longer_one() {
    let codec = [&["mpeg2video", "-bf", "2"], &FINE[..]].concat();
    let gone = cut_from_a_longer_one("mpeg2", &codec, "mkv");
    assert!((21..COUNT - 2).contains(&gone), "{gone} gone");
}

/// A whole picture every thirty, and pictures between them that need those on both sides.
const EVERY_THIRTY: &str = "keyint=30:min-keyint=30:scenecut=0:b-adapt=0";

#[test]
fn h264_and_hevc_cut_from_longer_ones() {
    let params = format!("{EVERY_THIRTY}:bframes=2:open-gop=1");
    let h264 = ["libx264", "-qp", "0", "-x264-params", &params];
    assert_eq!(cut_from_a_longer_one("h264", &h264, "mkv"), 30);
    let params = format!("lossless=1:{params}");
    let hevc = ["libx265", "-x265-params", &params];
    assert_eq!(cut_from_a_longer_one("hevc", &hevc, "mkv"), 30);
}

/// HEVC may have pictures that are shown before a whole one but need nothing before it.
/// MKV does not say when to decode each, and ffmpeg guesses wrongly here. TS says.
#[test]
fn pictures_shown_before_the_first_one_stored_are_kept_if_they_can_be_decoded() {
    let params = format!("lossless=1:{EVERY_THIRTY}:bframes=2:open-gop=0:radl=2");
    let hevc = ["libx265", "-x265-params", &params];
    assert_eq!(cut_from_a_longer_one("leading", &hevc, "mkv"), 28);
    assert_eq!(cut_from_a_longer_one("leading", &hevc, "ts"), 28);
}

/// It has pictures from between whole ones before the first that can be decoded properly.
/// Some versions of ffmpeg make them anyway, from nothing.
#[test]
fn a_stream_that_begins_between_whole_pictures() {
    let from = source("between-source.mkv");
    let params = format!("lossless=1:{EVERY_THIRTY}:bframes=2:open-gop=1");
    let codec = ["-r", "30", "-c:v", "libx265", "-x265-params", &params];
    let whole = convert(&[], &from.0, &codec, "between-whole.ts");
    let later = ["-c", "copy", "-copyinkf", "-ss", "0.4"];
    let between = convert(&[], &whole.0, &later, "between.ts");
    assert_eq!(check_the_rest(&between), 30);
}
