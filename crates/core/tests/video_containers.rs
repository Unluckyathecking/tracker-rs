//! The right frame at the right time from awkward kinds of file.

mod made;

use made::{Clip, clip, convert, ready_made};
use std::io::Write;
use std::process::Command;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Frame, Picture, Video, VideoError, encode, find_ffmpeg};

const WIDTH: usize = 64;
const HEIGHT: usize = 48;
const COUNT: usize = 60;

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

/// Its times cannot be trusted, and the reason says so.
fn refused(file: &Clip) {
    let Err(VideoError::Unreadable(why)) = Video::open(&file.0) else {
        panic!("it was opened");
    };
    assert!(why.contains("repeat") && why.contains("original"), "{why}");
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

#[test]
fn brightness_from_0_to_255_is_brought_to_16_to_235() {
    let stored: [[u8; 3]; 5] = [
        [0, 128, 128],
        [64, 30, 128],
        [128, 128, 220],
        [200, 255, 0],
        [255, 128, 128],
    ];
    let pictures = stored.map(|[y, u, v]| {
        let data = [[y].repeat(34 * 18), [u].repeat(17 * 9), [v].repeat(17 * 9)].concat();
        Yuv::new(34, 18, data).unwrap()
    });
    let usual = clip("usual.mkv");
    encode(&usual.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    assert_eq!(colours(&usual), stored);
    let narrowed = |v: u8, size: f64, from: f64, to: f64| (f64::from(v) - from) * size / 255.0 + to;
    // Lossless, and unlike FFV1 able to hold the full range. Older versions of ffmpeg
    // convert 8-bit H.264 unasked, but the others only if told what they are.
    let plain = "setparams=range=pc";
    let deep = "format=yuv420p10le,setparams=range=pc";
    let h264 = ["-c:v", "libx264", "-qp", "0"];
    let hevc = ["-c:v", "libx265", "-x265-params", "lossless=1"];
    let vp9 = ["-c:v", "libvpx-vp9", "-lossless", "1"];
    let clips = [
        ("full-h264.mkv", plain, h264),
        ("full-vp9.webm", plain, vp9),
        ("deep-h264.mkv", deep, h264),
        ("deep-hevc.mp4", deep, hevc),
        ("deep-vp9.webm", deep, vp9),
    ];
    for (name, filters, codec) in clips {
        if filters == deep && !can_make_10_bits(name, codec[1]) {
            continue;
        }
        let range = ["-vf", filters, "-color_range", "pc"];
        let full = convert(&[], &usual.0, &[range, codec].concat(), name);
        for (seen, [y, u, v]) in colours(&full).into_iter().zip(stored) {
            let expected = [
                narrowed(y, 219.0, 0.0, 16.0),
                narrowed(u, 224.0, 128.0, 128.0),
                narrowed(v, 224.0, 128.0, 128.0),
            ];
            for (seen, expected) in seen.into_iter().zip(expected) {
                let off = (f64::from(seen) - expected).abs();
                assert!(off <= 1.0, "{name}: {seen} for {expected}");
            }
        }
    }
}

/// The colour near the middle of each frame.
fn colours(file: &Clip) -> Vec<[u8; 3]> {
    let frames = Video::open(&file.0).unwrap().frames(0, Picture::Yuv);
    let image = |frame: Result<Frame, _>| frame.unwrap().into_yuv().unwrap();
    let middle = |image: Yuv| [0, 1, 2].map(|p| image.plane(p).0[50]);
    frames.unwrap().map(image).map(middle).collect()
}

/// Whether a clip with ten bits a sample is there, or can be made. Says so if not.
fn can_make_10_bits(name: &str, encoder: &str) -> bool {
    let can = if let Some(folder) = ready_made() {
        folder.join(name).exists()
    } else {
        let help = Command::new(find_ffmpeg().unwrap())
            .args(["-hide_banner", "-h", &format!("encoder={encoder}")])
            .output()
            .unwrap();
        String::from_utf8_lossy(&help.stdout).contains("yuv420p10le")
    };
    if !can {
        // Unlike with `eprintln`, this is seen even when the test passes.
        let mut log = std::io::stderr();
        writeln!(log, "SKIPPED {name}: ffmpeg cannot make it").unwrap();
    }
    can
}

/// Cut where a whole picture is stored. The two stored after it but shown before it need
/// pictures left in the other piece, so nobody can decode them.
#[test]
fn a_clip_cut_from_a_longer_one() {
    let from = source("cut-source.mkv");
    let codec = ["-c:v", "mpeg2video", "-r", "30", "-bf", "2"];
    let whole = convert(&[], &from.0, &[&codec[..], &FINE].concat(), "uncut.mkv");
    let cut = ["-c", "copy", "-f", "segment", "-segment_times", "0.7"];
    // Named by the time of day, which this name leaves out, so the second replaces the first.
    let one_name = ["-strftime", "1"];
    let second = convert(&[], &whole.0, &[&cut[..], &one_name].concat(), "cut.mkv");
    let video = Video::open(&second.0).unwrap();
    let frame = video.frames(0, Picture::Yuv).unwrap().next().unwrap();
    let shade = frame.unwrap().data[WIDTH * HEIGHT / 2 + WIDTH / 2];
    let begins = (usize::from(shade) - 20 + 1) / 3;
    assert!((21..COUNT - 2).contains(&begins), "begins at {begins}");
    check(&second, begins);
    // None of those is reported as a picture that could not be read.
    let mut frames = video.frames(0, Picture::Yuv).unwrap();
    assert_eq!(frames.by_ref().count(), COUNT - begins);
    assert_eq!(frames.note(), None);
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
    let encoder = if ready_made().is_some() {
        // It will not be used.
        &encoders[0]
    } else {
        let usable = Command::new(find_ffmpeg().unwrap())
            .args(["-hide_banner", "-encoders"])
            .output()
            .unwrap();
        let usable = String::from_utf8_lossy(&usable.stdout).into_owned();
        let encoder = encoders.iter().find(|e| usable.contains(e[1]));
        encoder.expect("this test needs an ffmpeg that can write HEVC")
    };
    let quality = ["-b:v", "2M"];
    check(
        &convert(&[], &from.0, &[&encoder[..], &quality].concat(), "hevc.ts"),
        0,
    );
}

/// In `.mpg` files small pictures share a packet, and only one of them gets a time.
/// ffmpeg guesses the rest, and gives two pictures the same time in some files.
#[test]
fn mpeg_files_that_time_only_a_few_pictures() {
    let from = source("mpg-source.mkv");
    let sound = ["-f", "lavfi", "-i", "sine=duration=2"];
    let first = ["-c:v", "mpeg1video"];
    let second = ["-c:v", "mpeg2video"];
    let reordered = [&second[..], &["-bf", "2"], &FINE].concat();
    check(&convert(&[], &from.0, &first, "one.mpg"), 0);
    check(&convert(&[], &from.0, &reordered, "two.mpg"), 0);
    let both = [&sound[..], &second].concat();
    let shorter = [&both[..], &["-ss", "0.333"]].concat();
    check(&convert(&[], &from.0, &shorter, "shorter.mpg"), 10);
    // No picture is missing here either. But the file ends before a time that would
    // close its last gap, so the times cannot show that.
    refused(&convert(&[], &from.0, &both, "sound.mpg"));
}

/// ffmpeg puts all but the first few of these a frame late, and nothing after shows
/// that. The times only ever increase.
#[test]
fn an_mpeg_file_with_a_gap_and_no_repeat_is_refused() {
    let from = clip("gap-source.mkv");
    let flat = |_| Yuv::new(WIDTH, HEIGHT, vec![128; Yuv::byte_len(WIDTH, HEIGHT)]).unwrap();
    encode(&from.0, 50.0, Codec::Lossless, None, (0..300).map(flat)).unwrap();
    let codec = ["-c:v", "mpeg1video", "-q:v", "2", "-f", "vob"];
    refused(&convert(&[], &from.0, &codec, "gap.mpg"));
}

/// To fill a television's sixty fields a second, film holds its frames for two fields
/// and three in turn. The file marks those to hold for longer.
#[test]
fn an_mpeg_file_made_from_film_keeps_its_uneven_times() {
    let from = source("film-source.mkv");
    let codec = ["-c:v", "mpeg2video", "-flags", "+ildct"];
    let codec = [&codec[..], &FINE].concat();
    let film = convert(&[], &from.0, &codec, "film.m2v");
    let mut data = std::fs::read(&film.0).unwrap();
    // The start of what MPEG-2 adds about each picture.
    let starts: Vec<usize> = (0..data.len())
        .filter(|&i| data[i..].starts_with(&[0, 0, 1, 0xB5]) && data[i + 4] >> 4 == 8)
        .collect();
    assert_eq!(starts.len(), COUNT);
    for (n, start) in starts.into_iter().enumerate() {
        // Not the last, whose own length ffmpeg 4.4 adds to its time.
        let is_held = n % 2 == 1 && n + 1 < COUNT;
        data[start + 7] |= if is_held { 2 } else { 0 };
        // It must also say that both fields were filmed at once.
        data[start + 8] |= 0x80;
    }
    std::fs::write(&film.0, data).unwrap();
    let before = ["-fflags", "+genpts"];
    let file = convert(&before, &film.0, &["-c", "copy"], "film.mpg");
    let times = (0..COUNT).map(|n| (n as f64 + (n / 2) as f64 / 2.0) / 30.0);
    check_order(&file, &times.collect::<Vec<_>>());
}

#[test]
fn webm_from_browsers_and_screen_recorders() {
    let from = source("webm-source.mkv");
    for (codec, name) in [("libvpx", "vp8.webm"), ("libvpx-vp9", "vp9.webm")] {
        let codec = ["-c:v", codec, "-b:v", "1M", "-g", "30"];
        check(&convert(&[], &from.0, &codec, name), 0);
    }
}

#[test]
fn formats_of_old_cameras_and_phones() {
    let from = source("old-source.mkv");
    for (codec, name) in [
        ("wmv2", "old.wmv"),
        ("flv", "old.flv"),
        ("mpeg4", "old.3gp"),
    ] {
        let codec = ["-c:v", codec, "-r", "30"];
        check(
            &convert(&[], &from.0, &[&codec[..], &FINE].concat(), name),
            0,
        );
    }
}

/// As [`check`], for files whose brightness is stored on another scale. Each picture
/// is still brighter than the one before, so they can be told apart.
fn check_order(file: &Clip, times: &[f64]) {
    let video = Video::open(&file.0).unwrap();
    let from = |start| {
        let frames = video.frames(start, Picture::Yuv).unwrap();
        frames.map(|frame| {
            let frame = frame.unwrap();
            let shade = frame.data[WIDTH * HEIGHT / 2 + WIDTH / 2];
            (frame.index, frame.time, shade)
        })
    };
    assert_eq!(video.frame_count(), times.len());
    let all: Vec<_> = from(0).collect();
    let mut frames = video.frames(0, Picture::Yuv).unwrap();
    assert_eq!(frames.by_ref().count(), times.len());
    assert_eq!(frames.note(), None);
    assert_eq!(all.len(), times.len());
    assert!(all.windows(2).all(|pair| pair[0].2 < pair[1].2), "{all:?}");
    for (n, (index, time, _)) in all.iter().enumerate() {
        assert_eq!(*index, n);
        assert!((time - times[n]).abs() < 0.0011, "{n} at {time}");
        assert!((video.time(n) - times[n]).abs() < 0.0011);
        assert_eq!(from(n).next(), Some(all[n]));
    }
}

#[test]
fn motion_jpeg_from_old_cameras() {
    let from = source("jpeg-source.mkv");
    let codec = ["-c:v", "mjpeg", "-q:v", "2", "-r", "30"];
    let times: Vec<f64> = (0..COUNT).map(|n| n as f64 / 30.0).collect();
    check_order(&convert(&[], &from.0, &codec, "camera.avi"), &times);
}

/// The delays are written over afterwards, so they do not depend on what ffmpeg
/// makes of uneven times.
#[test]
fn an_animated_gif_with_uneven_delays() {
    const DELAYS: [u8; 4] = [3, 10, 4, 7];
    let from = source("gif-source.mkv");
    let file = convert(&[], &from.0, &["-pix_fmt", "gray"], "uneven.gif");
    let mut data = std::fs::read(&file.0).unwrap();
    // A block before each picture holds its delay in hundredths of a second.
    let starts: Vec<usize> = (0..data.len())
        .filter(|&i| data[i..].starts_with(&[0x21, 0xF9, 4]))
        .collect();
    assert_eq!(starts.len(), COUNT);
    let mut times = Vec::new();
    let mut hundredths = 0;
    for (n, start) in starts.into_iter().enumerate() {
        let delay = DELAYS[n % DELAYS.len()];
        data[start + 4..start + 6].copy_from_slice(&[delay, 0]);
        times.push(f64::from(hundredths) / 100.0);
        hundredths += i32::from(delay);
    }
    std::fs::write(&file.0, data).unwrap();
    check_order(&file, &times);
}

/// WebM counts in thousandths of a second, too coarse for a high-speed camera.
#[test]
fn more_pictures_than_the_clock_can_tell_apart_are_refused() {
    let from = source("fast-source.mkv");
    let codec = ["-c:v", "libvpx", "-b:v", "1M"];
    let file = convert(&["-r", "2000"], &from.0, &codec, "fast.webm");
    refused(&file);
}

/// The fourth picture was dropped, and two later ones share a time. Spacing them
/// evenly would hide both, and move the picture at 133 ms to 100 ms.
#[test]
fn a_dropped_picture_is_not_hidden_by_a_repeated_time() {
    let from = source("dropped-source.mkv");
    // Times in tenths of a millisecond, which the file then rounds. The eighth and
    // ninth are 266.6 and 267.3.
    let times = "setpts='if(between(N,3,7),N+1,N)*1000/3+7*eq(N,8)'";
    let filters = format!("settb=1/10000,{times}");
    let codec = ["-c:v", "ffv1", "-enc_time_base", "1:10000"];
    let rest = ["-vf", &filters, "-frames:v", "11"];
    let file = convert(&[], &from.0, &[codec, rest].concat(), "dropped.mkv");
    refused(&file);
}

/// VP8 may hold pictures that are never shown and only help to decode others.
/// Encoders choose where, so hide one that is there.
#[test]
fn a_hidden_picture_is_not_one_that_cannot_be_read() {
    const HIDDEN: usize = 10;
    let from = source("hidden-source.mkv");
    let codec = ["-c:v", "libvpx", "-b:v", "1M", "-g", "1000"];
    let file = convert(&[], &from.0, &codec, "hidden.webm");
    let mut data = std::fs::read(&file.0).unwrap();
    // The track, the time in milliseconds and no flags come before each picture.
    let [high, low] = (HIDDEN as u16 * 100 / 3).to_be_bytes();
    let block = [0x81, high, low, 0];
    let found: Vec<usize> = (0..data.len())
        .filter(|&i| data[i..].starts_with(&block))
        .collect();
    assert_eq!(found.len(), 1);
    // The first byte of a picture says whether to show it.
    let first = &mut data[found[0] + block.len()];
    assert_eq!(*first & 0x11, 0x11);
    *first &= !0x10;
    std::fs::write(&file.0, data).unwrap();
    let shown = (0..COUNT).filter(|&n| n != HIDDEN);
    let times: Vec<f64> = shown.map(|n| n as f64 / 30.0).collect();
    check_order(&file, &times);
}
