//! Real files through a real ffmpeg.

use std::path::PathBuf;
use std::process::Command;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::light::{Channel, Encoding, Line, peaks, profile_in_pixels};
use tracker_core::video::{Codec, Picture, Stop, Video, VideoError, encode, find_ffmpeg};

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

/// Red, green and blue in three stripes, which JPEG and half the colour points leave whole
/// in the middle.
const STRIPES: [[u8; 3]; 3] = [[200, 40, 40], [40, 180, 60], [30, 60, 210]];

/// Checked in, as the small ffmpeg that the program ships with writes no JPEG: 96 x 48,
/// then 960 x 768, and a file in which 48 x 24 follows the first.
const SMALL: &[u8] = include_bytes!("data/stripes.jpg");
const LARGE: &[u8] = include_bytes!("data/stripes_large.jpg");
const TWO: &[u8] = include_bytes!("data/stripes_two.jpg");

fn png(width: usize, height: usize) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    let pixels = (0..width * height).flat_map(|k| STRIPES[3 * (k % width) / width]);
    let pixels: Vec<u8> = pixels.collect();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    file
}

fn picture(file: &Clip) -> Result<Video, VideoError> {
    Video::open_pictures(std::slice::from_ref(&file.0), &Stop::default())
}

/// Its size, if it has one frame with the stripes in it, read as tools read them and as the
/// window shows them.
fn stripes(name: &str, file: &[u8]) -> (usize, usize) {
    let clip = clip(name);
    std::fs::write(&clip.0, file).unwrap();
    let video = picture(&clip).unwrap();
    assert_eq!((video.frame_count(), video.time(0)), (1, 0.0));
    let only = |picture| {
        let mut frames = video.frames(0, picture).unwrap();
        let frame = frames.next().unwrap().unwrap();
        assert!(frames.next().is_none() && frames.missing() == 0, "{name}");
        frame
    };
    let (width, height) = (video.width, video.height);
    let read = only(Picture::Yuv).into_yuv().unwrap();
    let shown = only(Picture::Rgba { max_width: 48 });
    assert_eq!((shown.width, shown.height), (48, 48 * height / width));
    let encoding = Encoding::usual(width, height);
    for (k, colour) in STRIPES.into_iter().enumerate() {
        let x = ((2 * k + 1) * width / 6) as f64;
        let line = Line {
            from: Point::new(x, 0.3 * height as f64),
            to: Point::new(x, 0.7 * height as f64),
            width: 3.0,
        };
        let light = profile_in_pixels(&read, encoding, &line).unwrap();
        let light = light.points[light.points.len() / 2].light;
        let there = 4 * ((shown.height / 2) * 48 + 8 + 16 * k);
        for (c, read) in [light.red, light.green, light.blue].into_iter().enumerate() {
            let is_near = |value: f64| (value - f64::from(colour[c])).abs() < 5.0;
            assert!(is_near(read), "{name}: {light:?} for {colour:?}");
            let shown = &shown.data[there..there + 3];
            assert!(is_near(shown[c].into()), "{name}: {shown:?} for {colour:?}");
        }
    }
    (width, height)
}

/// From 720 lines on, videos store colours another way, and photos do not.
#[test]
fn a_single_picture_is_a_clip_of_one_frame_in_its_colours() {
    assert_eq!(stripes("small.png", &png(96, 48)), (96, 48));
    assert_eq!(stripes("odd.PNG", &png(97, 49)), (97, 49));
    assert_eq!(stripes("large.png", &png(960, 768)), (960, 768));
    assert_eq!(stripes("small.jpg", SMALL), (96, 48));
    assert_eq!(stripes("large.JPEG", LARGE), (960, 768));
}

/// A line of light has to be found at the same place in every colour, or a known line that
/// is read in one and marked in another is off by half a pixel. Each line is drawn between
/// two pixels, 2.4 pixels wide, on a picture of 96 x 48: a red one at 24.3, a green one at 48.7
/// and a blue one at 72.0.
#[test]
fn a_coloured_line_is_at_the_same_place_in_every_colour() {
    const LINES: [f64; 3] = [24.3, 48.7, 72.0];
    let mut pixels = Vec::new();
    for k in 0..96 * 48 {
        let x = (k % 96) as f64 + 0.5;
        let bell = |at: f64| (-0.5 * ((x - at) / 2.4f64).powi(2)).exp();
        pixels.extend(LINES.map(|at| (40.0 + 180.0 * bell(at)).round() as u8));
    }
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, 96, 48);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();

    for (name, file) in [
        ("lines.png", &file[..]),
        ("lines half.jpg", include_bytes!("data/lines_420.jpg")),
        ("lines whole.jpg", include_bytes!("data/lines_444.jpg")),
    ] {
        let clip = clip(name);
        std::fs::write(&clip.0, file).unwrap();
        let video = picture(&clip).unwrap();
        let mut frames = video.frames(0, Picture::Yuv).unwrap();
        let image = frames.next().unwrap().unwrap().into_yuv().unwrap();
        let line = Line {
            from: Point::new(4.0, 24.0),
            to: Point::new(92.0, 24.0),
            width: 9.0,
        };
        let read = profile_in_pixels(&image, Encoding::usual(96, 48), &line).unwrap();
        let mut colours = [Channel::Red, Channel::Green, Channel::Blue].into_iter();
        for at in LINES {
            let mut near = Vec::new();
            for channel in [colours.next().unwrap(), Channel::Overall] {
                let peaks = peaks(&read, channel).peaks;
                let places = peaks.iter().map(|p| p.distance.value + 4.0);
                let place = places.min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()));
                near.push(place.unwrap_or(f64::NAN));
            }
            let is_right = near.iter().all(|place| (place - at).abs() < 0.1);
            assert!(is_right, "{name}: {at} was found at {near:?}");
        }
    }
}

/// Phones put a small one after the one that is shown.
#[test]
fn only_the_first_picture_in_a_file_counts() {
    assert_eq!(stripes("two.jpg", TWO), (96, 48));
}

/// ffmpeg would take such a name for that of a row of pictures, and open another file.
#[test]
fn damaged_pictures_are_refused_and_open_no_other_file() {
    let good = png(96, 48);
    let mut huge = good.clone();
    huge[16..24].fill(0x7f);
    let row = clip("row1.jpg");
    std::fs::write(&row.0, SMALL).unwrap();
    for (name, file) in [
        ("row%d.jpg", &b"no picture"[..]),
        ("empty.png", b""),
        ("half.png", &good[..good.len() / 2]),
        ("huge.png", &huge),
        ("words.png", b"these are only words, and not a picture"),
    ] {
        let clip = clip(name);
        std::fs::write(&clip.0, file).unwrap();
        let opened = picture(&clip);
        assert!(opened.is_err(), "{name}: {opened:?}");
    }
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
