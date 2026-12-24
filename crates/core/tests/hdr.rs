//! HDR clips are known by the brightness curve that the file names, and light is
//! not measured in them.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tracker_core::image::Yuv;
use tracker_core::light::{Encoding, HdrError, Matrix, Range};
use tracker_core::video::{Codec, Feed, Picture, Ratio, Times, Video, encode, find_ffmpeg};

struct Clip(PathBuf);

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn clip(name: &str) -> Clip {
    Clip(std::env::temp_dir().join(format!("tracker-hdr-{}-{name}", std::process::id())))
}

/// A copy that says its colours are those of HDR, and its brightness follows this
/// curve. The pictures stay as they were.
fn labelled(from: &Path, curve: &str, codec: &str, name: &str) -> Clip {
    let file = clip(name);
    // Without all three, MP4 files are written with none.
    let label = [
        ["-color_primaries", "bt2020"],
        ["-colorspace", "bt2020nc"],
        ["-color_trc", curve],
    ];
    let made = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-nostdin", "-y"])
        // Before the input it goes on the pictures, after it on the file.
        .args(label.as_flattened())
        .arg("-i")
        .arg(from)
        .args(["-c:v", codec])
        .args(label.as_flattened())
        .arg(&file.0)
        .status()
        .unwrap();
    assert!(made.success(), "{name}");
    file
}

#[test]
fn a_clip_that_says_it_is_hdr_is_known_to_be() {
    let plain = clip("plain.mkv");
    let pictures = (0..5).map(|n| Yuv::new(64, 48, vec![100 + n; Yuv::byte_len(64, 48)]).unwrap());
    encode(&plain.0, 30.0, Codec::Lossless, None, pictures).unwrap();
    let video = Video::open(&plain.0).unwrap();
    assert!(!video.hdr && Encoding::usual(&video).is_ok());
    let curves = [
        ("bt709", false),
        ("bt2020-10", false),
        ("smpte2084", true),
        ("arib-std-b67", true),
    ];
    for (curve, hdr) in curves {
        for (codec, kind) in [("ffv1", "mkv"), ("mpeg4", "mp4")] {
            let name = format!("{curve}.{kind}");
            let file = labelled(&plain.0, curve, codec, &name);
            let video = Video::open(&file.0).unwrap();
            assert_eq!(video.hdr, hdr, "{name}");
            assert_eq!(Encoding::usual(&video).is_err(), hdr, "{name}");
            // It can still be watched and followed.
            assert_eq!(video.frames(0, Picture::Yuv).unwrap().count(), 5);
        }
    }
}

#[test]
fn light_is_refused_in_hdr_and_guessed_from_the_size_otherwise() {
    let video = |width, height, hdr| {
        let base = Ratio { top: 1, bottom: 30 };
        let times = Times::new(base, vec![0, 1]).unwrap();
        let source = Arc::new(Feed::default());
        let mut video = Video::new("clip.mov".into(), (width, height), times, source);
        video.hdr = hdr;
        Encoding::usual(&video)
    };
    let usual = |matrix| {
        let range = Range::Limited;
        Ok(Encoding { matrix, range })
    };
    assert_eq!(video(1920, 1080, false), usual(Matrix::Bt709));
    assert_eq!(video(640, 480, false), usual(Matrix::Bt601));
    assert_eq!(video(1920, 1080, true), Err(HdrError));
    let said = HdrError.to_string();
    assert!(said.starts_with("Light cannot be measured in this video. It is an HDR video, "));
    assert!(!said.contains("  "), "{said}");
}
