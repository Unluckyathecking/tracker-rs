//! Clips with what was measured drawn on them, read back and checked.

use std::fs::{self, File};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use tracker_core::demo;
use tracker_core::film::{Film, FilmError, Kind, Show};
use tracker_core::geom::Point;
use tracker_core::project::{Clip, ClipRange, Mark, Project, TrackedObject};
use tracker_core::video::{Frame, Picture, Stop, Video, VideoError};

const BLUE: [u8; 3] = [0x56, 0xb4, 0xe9];
const ORANGE: [u8; 3] = [0xe6, 0x9f, 0x00];
const WHITE: [u8; 3] = [255; 3];
const GREY: [u8; 3] = [170; 3];

const NOTHING: Show = Show {
    marks: false,
    trails: false,
    axes: false,
    labels: false,
};

const FULL: Picture = Picture::Rgba {
    max_width: usize::MAX,
};

/// A folder with the sample clip in it, removed afterwards.
struct Folder {
    path: PathBuf,
    video: Video,
}

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("tracker-film-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        let clip = path.join("clip.mp4");
        demo::write(&clip).unwrap();
        let video = Video::open(&clip).unwrap();
        Self { path, video }
    }

    fn project(&self) -> Project {
        Project::new(Clip::of(&self.video))
    }

    /// The names in it besides the clip.
    fn others(&self) -> Vec<String> {
        let names = fs::read_dir(&self.path).unwrap();
        let mut names: Vec<_> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "clip.mp4")
            .collect();
        names.sort();
        names
    }

    fn write(&self, film: &Film, name: &str) -> Result<Vec<String>, FilmError> {
        film.write(&self.path.join(name), &Stop::default(), |_| {})
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn range(start: usize, end: usize, step: usize) -> ClipRange {
    ClipRange {
        start,
        end,
        step: NonZeroUsize::new(step).unwrap(),
    }
}

fn every(video: &Video) -> Vec<Frame> {
    let frames = video.frames(0, FULL).unwrap();
    frames.map(Result::unwrap).collect()
}

fn at(frame: &Frame, x: usize, y: usize) -> [u8; 3] {
    let start = 4 * (y * frame.width + x);
    frame.data[start..start + 3].try_into().unwrap()
}

/// How far apart two colours are, as the largest difference in red, green or blue.
fn apart(a: [u8; 3], b: [u8; 3]) -> u8 {
    (0..3).map(|n| a[n].abs_diff(b[n])).max().unwrap()
}

fn png(path: PathBuf) -> Frame {
    let file = std::io::BufReader::new(File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    let data = data.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]);
    Frame {
        index: 0,
        time: 0.0,
        width: info.width as usize,
        height: info.height as usize,
        data: data.collect(),
    }
}

/// Two objects in the first frames, each 40 pixels further along in each. The first
/// one was not found in frame 3, and its mark in frame 1 is far off and left out.
fn marked(folder: &Folder) -> Project {
    let mut project = folder.project();
    project.objects = vec![TrackedObject::new("Ball"), TrackedObject::new("Cart")];
    for (object, y) in [(0, 200.5), (1, 350.5)] {
        for frame in 0..6 {
            let pixel = Point::new(100.5 + 40.0 * frame as f64, y);
            let mark = Mark::by_hand(folder.video.time(frame), pixel, 5.0);
            project.put(object, frame, mark);
        }
    }
    let ball = &mut project.objects[0];
    ball.marks.remove(&3);
    ball.missed.insert(3);
    ball.marks.get_mut(&1).unwrap().pixel.y = 100.5;
    ball.left_out.insert(1);
    project.calibration.origin = Some(Point::new(450.5, 300.5));
    project.time_origin = Some(folder.video.time(2));
    project
}

#[test]
fn a_video_keeps_each_frame_and_its_time() {
    let folder = Folder::new("video");
    let mut project = folder.project();
    project.objects = vec![TrackedObject::new("Ball")];
    for frame in 0..demo::FRAMES {
        let time = demo::time(frame);
        project.put(0, frame, Mark::by_hand(time, demo::pixel(time), 30.0));
    }
    project.range = Some(range(5, 50, 3));
    let film = Film::new(&folder.video, &project, Kind::Video);
    let mut told = Vec::new();
    let to = folder.path.join("film.mp4");
    let notes = film.write(&to, &Stop::default(), |n| told.push(n)).unwrap();
    assert_eq!(notes, Vec::<String>::new());
    assert_eq!(told, (1..=16).collect::<Vec<_>>());
    assert_eq!(folder.others(), ["film.mp4"]);

    let written = Video::open(&to).unwrap();
    assert_eq!((written.width, written.height), (640, 480));
    assert_eq!(written.frame_count(), 16);
    let plain = every(&folder.video);
    for (n, frame) in every(&written).iter().enumerate() {
        let source = 5 + 3 * n;
        let time = demo::time(source) - demo::time(5);
        assert!((written.time(n) - time).abs() < 5e-5, "{n}");
        // The ring is where the ball was. Its colour is blurred by the compression.
        let ball = demo::pixel(demo::time(source));
        let ring = |frame: &Frame| {
            let step = std::f64::consts::TAU / 60.0;
            let found = (0..60).filter(|k| {
                let out = Point::new(30.0, 0.0).rotated(step * f64::from(*k));
                let place = ball + out;
                apart(at(frame, place.x as usize, place.y as usize), BLUE) < 70
            });
            found.count()
        };
        let (drawn, before) = (ring(frame), ring(&plain[source]));
        assert!(drawn > 45 && before < 15, "{n}: {drawn}, {before}");
    }
}

#[test]
fn pictures_show_marks_trails_and_axes() {
    let folder = Folder::new("pictures");
    let project = marked(&folder);
    let mut film = Film::new(&folder.video, &project, Kind::Pictures);
    film.range = range(0, 5, 1);
    assert_eq!(folder.write(&film, "drawn").unwrap(), Vec::<String>::new());
    let mut names: Vec<_> = (0..6).map(|n| format!("frame-{n:06}.png")).collect();
    names.push("times.csv".into());
    let read = |name: &String| png(folder.path.join("drawn").join(name));
    let mut found: Vec<_> = fs::read_dir(folder.path.join("drawn"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    assert_eq!(found, names);
    let drawn: Vec<Frame> = names[..6].iter().map(read).collect();
    let plain = every(&folder.video);
    let untouched = |n: usize, x: usize, y: usize| at(&drawn[n], x, y) == at(&plain[n], x, y);

    for (n, picture) in drawn.iter().enumerate() {
        // The axes, with y upwards, and not the other way.
        assert_eq!(at(picture, 480, 300), WHITE, "{n}");
        assert_eq!(at(picture, 450, 270), WHITE, "{n}");
        assert!(untouched(n, 420, 300) && untouched(n, 450, 330), "{n}");
        // A ring six pixels out, the least there is, and only on this frame's mark.
        let x = 100 + 40 * n;
        assert_eq!(at(picture, x + 6, 350), ORANGE, "{n}");
        assert_eq!(at(picture, x, 356), ORANGE, "{n}");
        assert!(untouched(n, x, 370), "{n}");
        // Its trail goes back to the first one, and no further on.
        for before in 0..n {
            assert_eq!(at(picture, 120 + 40 * before, 350), ORANGE, "{n}");
        }
        assert!(untouched(n, x + 20, 350), "{n}");
        // The time is in the corner.
        let corner = (0..90 * 30).filter(|k| !untouched(n, k % 90, k / 90));
        assert!(corner.count() > 200, "{n}");
        assert!(untouched(n, 300, 450), "{n}");
    }
    // The mark that is left out is grey in its own frame, and in no trail.
    assert_eq!(at(&drawn[1], 146, 100), GREY);
    assert!(untouched(5, 146, 100) && untouched(5, 140, 100));
    assert_eq!(at(&drawn[5], 140, 200), BLUE);
    // The trail is broken where the ball was not found.
    assert!(untouched(5, 220, 200));
    assert_eq!(at(&drawn[5], 280, 200), BLUE);

    let table = fs::read_to_string(folder.path.join("drawn/times.csv")).unwrap();
    let mut lines = table.lines();
    assert_eq!(lines.next(), Some("picture,t (s)"));
    for (n, line) in lines.enumerate() {
        let (name, time) = line.split_once(',').unwrap();
        assert_eq!(name, names[n]);
        let time: f64 = time.parse().unwrap();
        assert!((time - (demo::time(n) - demo::time(2))).abs() < 5e-5, "{n}");
    }
}

#[test]
fn only_what_is_asked_for_is_drawn() {
    let folder = Folder::new("show");
    let project = marked(&folder);
    let mut film = Film::new(&folder.video, &project, Kind::Pictures);
    film.range = range(2, 2, 1);
    let mut draw = |show: Show, name: &str| {
        film.show = show;
        folder.write(&film, name).unwrap();
        png(folder.path.join(name).join("frame-000002.png"))
    };
    let plain = draw(NOTHING, "nothing");
    assert_eq!(plain.data, every(&folder.video)[2].data);
    let changed = |picture: &Frame, x: usize, y: usize| at(picture, x, y) != at(&plain, x, y);
    // On a ring, on a trail, on an axis, and in the letters of the time.
    let places = [(186, 350), (120, 350), (480, 300)];
    let mut check = |show: Show, name: &str, wanted: [bool; 4]| {
        let picture = draw(show, name);
        let found = places.map(|(x, y)| changed(&picture, x, y));
        assert_eq!(found, wanted[..3], "{name}");
        let corner = (0..90 * 30).any(|k| changed(&picture, k % 90, k / 90));
        assert_eq!(corner, wanted[3], "{name}");
    };
    let marks = Show {
        marks: true,
        ..NOTHING
    };
    check(marks, "marks", [true, false, false, false]);
    let trails = Show {
        trails: true,
        ..NOTHING
    };
    check(trails, "trails", [false, true, false, false]);
    let axes = Show {
        axes: true,
        ..NOTHING
    };
    check(axes, "axes", [false, false, true, false]);
    let labels = Show {
        labels: true,
        ..NOTHING
    };
    check(labels, "labels", [false, false, false, true]);
}

/// Every frame lasts at least 0.7 of a 60th of a second, so some have to go.
#[test]
fn a_gif_plays_at_the_right_speed() {
    let folder = Folder::new("gif");
    let project = marked(&folder);
    let mut film = Film::new(&folder.video, &project, Kind::Gif);
    let read = |name: &str| {
        let file = File::open(folder.path.join(name)).unwrap();
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut reader = options.read_info(file).unwrap();
        let size = (reader.width(), reader.height());
        let mut frames = Vec::new();
        let mut time = 0;
        while let Some(frame) = reader.read_next_frame().unwrap() {
            frames.push((time, frame.buffer.to_vec()));
            time += u64::from(frame.delay);
        }
        (size, frames, time)
    };
    film.range = range(0, 58, 2);
    assert_eq!(
        folder.write(&film, "even.gif").unwrap(),
        Vec::<String>::new()
    );
    let (size, frames, end) = read("even.gif");
    assert_eq!((size, frames.len()), ((640, 480), 30));
    let in_time = |hundredths: u64, frame: usize| {
        (hundredths as f64 / 100.0 - demo::time(frame)).abs() < 0.0051
    };
    for (n, (time, picture)) in frames.iter().enumerate() {
        assert!(in_time(*time, 2 * n), "{n}: {time}");
        // White of the axis, as near as 256 colours come.
        let start = 4 * (300 * 640 + 480);
        let colour = picture[start..start + 3].try_into().unwrap();
        assert!(apart(colour, WHITE) < 30, "{n}: {colour:?}");
    }
    // The last picture lasts as long as the one before it.
    let last = demo::time(58) - demo::time(56);
    assert!((end as f64 / 100.0 - demo::time(58) - last).abs() < 0.011);

    film.range = range(0, 59, 1);
    film.max_width = 160;
    let notes = folder.write(&film, "all.gif").unwrap();
    let (size, frames, _) = read("all.gif");
    assert_eq!(size, (160, 120));
    let left_out = 60 - frames.len();
    assert!((5..30).contains(&left_out), "{left_out}");
    assert!(notes.len() == 1 && notes[0].contains(&format!("so {left_out} of them")));
    // Each is still one of the clip's, at the clip's time.
    for (time, _) in frames {
        assert!((0..60).any(|frame| in_time(time, frame)), "{time}");
    }
}

#[test]
fn a_film_can_be_smaller() {
    let folder = Folder::new("smaller");
    let project = marked(&folder);
    let mut film = Film::new(&folder.video, &project, Kind::Video);
    film.range = range(0, 3, 1);
    // Videos need an even number of columns.
    film.max_width = 321;
    folder.write(&film, "small.MP4").unwrap();
    let written = Video::open(&folder.path.join("small.MP4")).unwrap();
    assert_eq!((written.width, written.height), (322, 240));
    // The axis is still where it was, at half the size.
    let colour = at(&every(&written)[0], 240, 150);
    assert!(apart(colour, WHITE) < 70, "{colour:?}");
}

#[test]
fn stopping_leaves_nothing_behind() {
    let folder = Folder::new("stop");
    let project = marked(&folder);
    for (kind, name) in [
        (Kind::Video, "film.mp4"),
        (Kind::Gif, "film.gif"),
        (Kind::Pictures, "film"),
    ] {
        let film = Film::new(&folder.video, &project, kind);
        for when in [0, 1, 20, demo::FRAMES] {
            let stop = Stop::default();
            if when == 0 {
                stop.stop();
            }
            let each = |n: usize| {
                if n == when {
                    stop.stop();
                }
            };
            let stopped = film.write(&folder.path.join(name), &stop, each);
            assert!(
                matches!(stopped, Err(FilmError::Video(VideoError::Cancelled))),
                "{name}, {when}: {stopped:?}"
            );
            assert_eq!(folder.others(), Vec::<String>::new(), "{name}, {when}");
        }
    }
}

#[test]
fn nothing_is_lost_or_left_behind_when_it_cannot_be_written() {
    let folder = Folder::new("refused");
    let clip = fs::read(&folder.video.path).unwrap();
    let project = marked(&folder);
    fs::write(folder.path.join("old.mp4"), "mine").unwrap();
    fs::create_dir(folder.path.join("full")).unwrap();
    fs::write(folder.path.join("full/mine"), "").unwrap();
    fs::create_dir(folder.path.join("empty")).unwrap();
    let mut film = Film::new(&folder.video, &project, Kind::Video);
    film.range = range(0, 2, 1);
    let refused = |film: &Film, name: &str, words: &str| {
        let why = folder.write(film, name).unwrap_err().to_string();
        assert!(why.contains(words), "{name}: {why}");
        assert_eq!(folder.others(), ["empty", "full", "old.mp4"], "{name}");
    };
    refused(&film, "clip.mp4", "the clip itself");
    refused(&film, "old.mp4", "already exists");
    refused(&film, "film.avi", "end in .mp4");
    refused(&film, "none/film.mp4", "no folder");
    film.replace = true;
    refused(&film, "clip.mp4", "the clip itself");
    refused(&film, "empty/../clip.mp4", "the clip itself");
    film.kind = Kind::Pictures;
    refused(&film, "full", "already exists");
    refused(&film, "old.mp4", "already exists");
    film.kind = Kind::Video;
    film.range = range(3, 60, 1);
    refused(&film, "new.mp4", "frames 0 to 59");
    film.range = range(3, 2, 1);
    refused(&film, "new.mp4", "frames 0 to 59");
    let mut other = project.clone();
    other.clip.frames = 61;
    let film_of_other = Film::new(&folder.video, &other, Kind::Video);
    refused(&film_of_other, "new.mp4", "not the video");

    assert_eq!(fs::read(&folder.video.path).unwrap(), clip);
    assert_eq!(fs::read(folder.path.join("old.mp4")).unwrap(), b"mine");
    // What may be replaced is.
    film.range = range(0, 2, 1);
    folder.write(&film, "old.mp4").unwrap();
    let new = Video::open(&folder.path.join("old.mp4")).unwrap();
    assert_eq!(new.frame_count(), 3);
    film.kind = Kind::Pictures;
    folder.write(&film, "empty").unwrap();
    assert_eq!(folder.others(), ["empty", "full", "old.mp4"]);
    assert!(folder.path.join("empty/frame-000002.png").exists());
}

#[test]
fn what_cannot_be_shown_is_told() {
    let folder = Folder::new("notes");
    let mut project = marked(&folder);
    project.objects[0].name = "球".into();
    project.calibration.origin = Some(Point::new(-50.0, 300.0));
    let mut film = Film::new(&folder.video, &project, Kind::Pictures);
    film.range = range(0, 0, 1);
    let notes = folder.write(&film, "a").unwrap().join(" ");
    assert!(notes.contains("zero point is outside"), "{notes}");
    assert!(notes.contains("no shape for some letters"), "{notes}");
    film.show = NOTHING;
    assert_eq!(folder.write(&film, "b").unwrap(), Vec::<String>::new());
}
