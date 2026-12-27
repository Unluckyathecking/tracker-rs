//! Numbered pictures opened as a clip, from real files.

use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tracker_core::calibration::CalibrationError;
use tracker_core::film::Film;
use tracker_core::geom::Point;
use tracker_core::project::{ClipRange, Mark, Project, TrackedObject};
use tracker_core::video::{Offer, Picture, Stop, Video, VideoError, find_ffmpeg};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("tracker-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn put(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, data).unwrap();
        path
    }
}

const SIZE: (u32, u32) = (34, 18);

/// A grey picture, a little lighter at the left edge.
fn png(grey: u8, (width, height): (u32, u32)) -> Vec<u8> {
    let mut data = Vec::new();
    let mut to = png::Encoder::new(&mut data, width, height);
    to.set_color(png::ColorType::Grayscale);
    to.set_depth(png::BitDepth::Eight);
    let mut to = to.write_header().unwrap();
    to.write_image_data(&vec![grey; (width * height) as usize])
        .unwrap();
    to.finish().unwrap();
    data
}

/// One colour, stored from the bottom.
fn bmp(rgb: [u8; 3], (width, height): (u32, u32)) -> Vec<u8> {
    let row = (3 * width as usize).next_multiple_of(4);
    let bytes = row * height as usize;
    let mut file = b"BM".to_vec();
    for number in [
        54 + bytes as u32,
        0,
        54,
        40,
        width,
        height,
        0x18_0001,
        0,
        bytes as u32,
        0,
        0,
        0,
        0,
    ] {
        file.extend(number.to_le_bytes());
    }
    let mut line: Vec<u8> = [rgb[2], rgb[1], rgb[0]].repeat(width as usize);
    line.resize(row, 0);
    file.extend(line.repeat(height as usize));
    file
}

/// Grey, in one strip.
fn tiff(grey: u8, (width, height): (u32, u32)) -> Vec<u8> {
    let tags = [
        (256, width),
        (257, height),
        (258, 8),
        (259, 1),
        (262, 1),
        (273, 8 + 2 + 9 * 12 + 4),
        (277, 1),
        (278, height),
        (279, width * height),
    ];
    let mut file = b"II*\0\x08\0\0\0\x09\0".to_vec();
    for (tag, value) in tags {
        file.extend(u16::to_le_bytes(tag));
        file.extend([4, 0, 1, 0, 0, 0]);
        file.extend(u32::to_le_bytes(value));
    }
    file.extend([0; 4]);
    file.extend(vec![grey; (width * height) as usize]);
    file
}

/// Dark at the left and light at the right, with a note of how the camera was held.
fn photo(turn: Option<u8>, (width, height): (usize, usize)) -> Vec<u8> {
    let mut run = Command::new(find_ffmpeg().unwrap())
        .args([
            "-v", "error", "-f", "rawvideo", "-pix_fmt", "yuvj420p", "-s",
        ])
        .arg(format!("{width}x{height}"))
        .args([
            "-i", "pipe:0", "-c:v", "mjpeg", "-q:v", "2", "-f", "rawvideo", "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut data: Vec<u8> = (0..width * height)
        .map(|i| if i % width < width / 2 { 40 } else { 200 })
        .collect();
    data.resize(width * height * 3 / 2, 128);
    std::io::Write::write_all(&mut run.stdin.take().unwrap(), &data).unwrap();
    let file = run.wait_with_output().unwrap().stdout;
    assert!(file.starts_with(b"\xff\xd8"), "no JPEG was written");
    let Some(turn) = turn else {
        return file;
    };
    let mut noted =
        b"\xff\xd8\xff\xe1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    noted.extend([turn, 0, 0, 0, 0, 0, 0]);
    noted.extend(&file[2..]);
    noted
}

fn open(files: &[PathBuf]) -> Result<Video, VideoError> {
    Video::open_pictures(files, &Stop::default())
}

fn offer(paths: &[PathBuf]) -> Offer {
    Offer::of(paths, &Stop::default()).unwrap()
}

/// The number of each frame that came, its time, and its brightness in the middle.
fn seen(video: &Video, start: usize) -> (Vec<(usize, f64, u8)>, usize) {
    let mut frames = video.frames(start, Picture::Yuv).unwrap();
    let mut all = Vec::new();
    for frame in frames.by_ref() {
        let frame = frame.unwrap();
        let middle = frame.width * (frame.height / 2) + frame.width / 2;
        all.push((frame.index, frame.time, frame.data[middle]));
    }
    (all, frames.missing())
}

fn video_grey(grey: u8) -> u8 {
    (16.0 + 219.0 * f64::from(grey) / 255.0).round() as u8
}

fn names(files: &[PathBuf]) -> Vec<&str> {
    files
        .iter()
        .map(|f| f.file_name().unwrap().to_str().unwrap())
        .collect()
}

fn is_near(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= 2
}

#[test]
fn a_run_is_put_in_order_of_its_numbers_whatever_the_names() {
    // Percent signs and other marks that mean something to ffmpeg.
    let folder = Folder::new("übung %03d ' 落下 [a]");
    // Windows has no colon in names.
    let mark = if cfg!(windows) { ';' } else { ':' };
    for n in [10_u8, 2, 1, 3] {
        folder.put(&format!("мяч 100%d{mark}{n}.png"), &png(20 * n, SIZE));
    }
    folder.put("notes.txt", b"not a picture");
    let one = folder.0.join(format!("мяч 100%d{mark}3.png"));
    let offer = offer(std::slice::from_ref(&one));
    let run = &offer.runs[0];
    let wanted = [1, 2, 3, 10].map(|n| format!("мяч 100%d{mark}{n}.png"));
    assert_eq!(names(&run.files), wanted);
    assert_eq!(
        run.notes[0],
        "Missing pictures: 4 to 9. The times allow for them."
    );
    assert!(run.notes[1].starts_with("More numbers are missing than there are pictures."));
    assert_eq!(run.problem, None);
    assert_eq!(names(&offer.chosen.unwrap().files), &wanted[2..3]);

    let video = open(&run.files).unwrap();
    assert_eq!(
        (video.width, video.height, video.frame_count()),
        (34, 18, 4)
    );
    assert_eq!(
        video.rate(),
        0.0,
        "nobody has said how fast they were taken"
    );
    let (all, missing) = seen(&video, 0);
    assert_eq!(missing, 0);
    for (n, (index, time, grey)) in all.iter().enumerate() {
        let number = [1, 2, 3, 10][n];
        assert_eq!((*index, *time), (n, f64::from(number - 1) / 10.0));
        assert!(
            is_near(*grey, video_grey(20 * number)),
            "{grey} for {number}"
        );
    }
    assert_eq!(all.len(), 4);
    assert_eq!(seen(&video, 2).0, &all[2..], "from anywhere, the same");
}

#[test]
fn damaged_pictures_leave_their_place_empty() {
    let folder = Folder::new("damaged");
    let good = |n: u8| png(20 * n, SIZE);
    let mut flipped = good(3);
    let middle = flipped.len() - 20;
    flipped[middle] ^= 0xff;
    folder.put("a1.png", &good(1));
    folder.put("a2.png", &good(2)[..45]);
    folder.put("a3.png", &flipped);
    folder.put("a4.png", b"");
    folder.put("a5.png", b"hello");
    folder.put("a6.png", &good(6));
    folder.put("a7.png", &bmp([9; 3], SIZE));
    folder.put("a8.png", &good(8));
    let offer = offer(std::slice::from_ref(&folder.0));
    let [run] = &offer.runs[..] else {
        panic!("{offer:?}")
    };
    let notes = run.notes.join(" ");
    for said in [
        "a4.png (it is empty)",
        "a5.png (it is damaged",
        "another kind",
        "stay empty",
    ] {
        assert!(notes.contains(said), "{said}: {notes}");
    }
    let video = open(&run.files).unwrap();
    assert_eq!(video.frame_count(), 8);
    let (all, missing) = seen(&video, 0);
    let places: Vec<_> = all.iter().map(|(index, _, _)| *index).collect();
    assert_eq!((places, missing), (vec![0, 5, 7], 5));
    assert_eq!(seen(&video, 3).0.len(), 2);

    // One that goes away or is changed later is missing too.
    fs::remove_file(&run.files[5]).unwrap();
    folder.put("a8.png", &png(1, (50, 50)));
    assert_eq!(seen(&video, 0), (vec![all[0]], 7));
}

#[test]
fn nothing_opens_if_no_picture_can_be_read() {
    let folder = Folder::new("all bad");
    for n in 0..5 {
        folder.put(&format!("a{n}.png"), b"hello");
        folder.put(&format!("b{n}.png"), &png(9, SIZE)[..60]);
    }
    let offer = offer(std::slice::from_ref(&folder.0));
    let why = offer.runs[0].problem.as_ref().unwrap();
    assert!(why.contains("a0.png") && why.contains("2 more"), "{why}");
    let why = open(&offer.runs[1].files).unwrap_err().to_string();
    assert!(
        why.contains("None of these pictures can be decoded"),
        "{why}"
    );
}

#[test]
fn every_kind_of_picture_has_its_own_colours() {
    let folder = Folder::new("kinds");
    for (name, data) in [
        ("a.png", png(200, SIZE)),
        ("a.bmp", bmp([200; 3], SIZE)),
        ("a.tif", tiff(200, SIZE)),
    ] {
        let video = open(&[folder.put(name, &data)]).unwrap();
        let (all, missing) = seen(&video, 0);
        assert_eq!((all.len(), missing), (1, 0), "{name}");
        assert!(is_near(all[0].2, video_grey(200)), "{name}: {all:?}");
    }
    let red = open(&[folder.put("red.bmp", &bmp([250, 10, 30], (1300, 800)))]).unwrap();
    let picture = Picture::Rgba { max_width: 100 };
    let frame = red.frames(0, picture).unwrap().next().unwrap().unwrap();
    assert_eq!((frame.width, frame.height), (100, 61));
    let near = |a: u8, b: u8| a.abs_diff(b) <= 4;
    let [r, g, b, _] = frame.data[4000..4004] else {
        panic!()
    };
    assert!(near(r, 250) && near(g, 10) && near(b, 30), "{r} {g} {b}");
}

#[test]
fn photos_are_shown_the_way_the_camera_was_held() {
    let folder = Folder::new("held");
    let stored = (64, 32);
    for (turn, size, is_light) in [
        // Whether the top left and the bottom right are light.
        (None, (64, 32), [false, true]),
        (Some(1), (64, 32), [false, true]),
        (Some(3), (64, 32), [true, false]),
        (Some(6), (32, 64), [false, true]),
        (Some(8), (32, 64), [true, false]),
    ] {
        let video = open(&[folder.put("p.jpg", &photo(turn, stored))]).unwrap();
        assert_eq!((video.width, video.height), size, "{turn:?}");
        let frame = video
            .frames(0, Picture::Yuv)
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let ends = [frame.data[0], frame.data[size.0 * size.1 - 1]];
        assert_eq!(ends.map(|grey| grey > 120), is_light, "{turn:?} {ends:?}");
    }
    let whole = photo(None, stored);
    for n in 1..5 {
        folder.put(
            &format!("q{n}.jpg"),
            if n == 3 {
                &whole[..whole.len() - 60]
            } else {
                &whole
            },
        );
    }
    let video = open(&offer(&[folder.0.join("q1.jpg")]).runs[0].files).unwrap();
    let (all, missing) = seen(&video, 0);
    assert_eq!((all.len(), missing), (3, 1), "half a photo is no photo");
}

#[test]
fn pictures_of_other_sizes_are_refused_in_words() {
    let folder = Folder::new("sizes");
    folder.put("a1.png", &png(9, SIZE));
    folder.put("a2.png", &png(9, (40, 18)));
    let offer = offer(&[folder.0.join("a1.png")]);
    let why = offer.runs[0].problem.clone().unwrap();
    assert!(why.contains("a2.png") && why.contains("40"), "{why}");
    assert_eq!(open(&offer.runs[0].files).unwrap_err().to_string(), why);
    assert!(
        open(&offer.chosen.unwrap().files).is_ok(),
        "one alone still opens"
    );
}

#[test]
fn a_folder_offers_every_run_in_it() {
    let folder = Folder::new("folder");
    let refused = |paths: &[PathBuf]| match Offer::of(paths, &Stop::default()) {
        Ok(offer) => panic!("{offer:?}"),
        Err(why) => why.to_string(),
    };
    assert!(refused(std::slice::from_ref(&folder.0)).contains("no pictures"));
    folder.put("x1.HEIC", b"");
    assert!(refused(std::slice::from_ref(&folder.0)).contains("Save them as JPEG"));
    let picture = png(9, SIZE);
    for name in [
        "cam1_1.png",
        "cam1_2.png",
        "cam1_3.png",
        "cam2_1.png",
        "cam2_2.png",
        "me.png",
    ] {
        folder.put(name, &picture);
    }
    folder.put("._cam1_4.png", b"macOS puts these there");
    fs::create_dir(folder.0.join("cam1_5.png")).unwrap();
    let all = offer(std::slice::from_ref(&folder.0));
    let ends: Vec<_> = all.runs.iter().map(|run| run.ends.clone()).collect();
    assert_eq!(
        ends,
        [["cam1_1.png", "cam1_3.png"], ["cam2_1.png", "cam2_2.png"]]
    );
    assert!(all.notes[1].contains("me.png"), "{:?}", all.notes);

    let path = |name: &str| folder.0.join(name);
    let two = offer(&[path("cam1_3.png"), path("cam1_1.png")]);
    assert_eq!(two.runs[0].files.len(), 3);
    assert_eq!(
        names(&two.chosen.unwrap().files),
        ["cam1_1.png", "cam1_3.png"]
    );
    let mixed = offer(&[path("cam1_3.png"), path("me.png")]);
    assert!(mixed.runs[0].problem.is_some(), "{mixed:?}");
    assert!(refused(&[path("me.png"), path("x1.HEIC")]).contains("x1.HEIC"));
    assert!(refused(&[path("me.png"), folder.0.clone()]).contains("not both"));
}

#[test]
fn thousands_of_pictures_open_from_their_heads() {
    let folder = Folder::new("thousands");
    let picture = png(9, SIZE);
    for n in 0..5000 {
        folder.put(&format!("a{n}.png"), &picture);
    }
    let run = offer(&[folder.0.join("a77.png")]).runs.remove(0);
    let video = open(&run.files).unwrap();
    assert_eq!(video.frame_count(), 5000);
    assert!((video.time(4999) - 499.9).abs() < 1e-9);
    let first = video
        .frames(4990, Picture::Yuv)
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(first.index, 4990);
    let stop = Stop::default();
    stop.stop();
    let stopped = Video::open_pictures(&run.files, &stop);
    assert!(matches!(stopped, Err(VideoError::Cancelled)), "{stopped:?}");
}

#[test]
fn a_project_finds_its_pictures_again_and_no_others() {
    let folder = Folder::new("again");
    for n in [8, 9, 10, 12] {
        folder.put(&format!("a{n}.png"), &png(n, SIZE));
    }
    let run = offer(&[folder.0.join("a9.png")]).runs.remove(0);
    let project = Project::of(&open(&run.files).unwrap());
    let file = folder.0.join("p.json");
    project.save(&file).unwrap();
    // Pictures that came later are not part of it.
    folder.put("a11.png", &png(1, SIZE));
    let moved = folder.0.join("moved to 新しい");
    fs::create_dir(&moved).unwrap();
    for name in [
        "a8.png", "a9.png", "a10.png", "a11.png", "a12.png", "p.json",
    ] {
        fs::rename(folder.0.join(name), moved.join(name)).unwrap();
    }
    let file = moved.join("p.json");
    let opened = Project::open(&file).unwrap();
    assert_eq!(opened, project);
    let files = opened.pictures_beside(&file).unwrap();
    assert_eq!(names(&files), ["a8.png", "a9.png", "a10.png", "a12.png"]);
    assert_eq!(Project::of(&open(&files).unwrap()), project);
    fs::remove_file(moved.join("a10.png")).unwrap();
    let why = opened.pictures_beside(&file).unwrap_err().to_string();
    assert!(why.contains("Missing: 10."), "{why}");
}

fn marked(path: &Path, count: usize) -> Project {
    let files: Vec<_> = (0..count).map(|n| path.join(format!("a{n}.png"))).collect();
    let video = open(&files).unwrap();
    let mut object = TrackedObject::new("Ball");
    for frame in 0..count {
        let place = Point::new(10.0 + 2.0 * frame as f64, 9.0);
        object
            .marks
            .insert(frame, Mark::by_hand(video.time(frame), place, 3.0));
    }
    let mut project = Project::of(&video);
    project.objects.push(object);
    project
}

#[test]
fn no_time_is_shown_before_somebody_has_typed_it() {
    let folder = Folder::new("times");
    for n in 0..9 {
        folder.put(&format!("a{n}.png"), &png(n, SIZE));
    }
    let mut project = marked(&folder.0, 9);
    let analyse = |project: &Project| project.analyse(&project.objects[0]);
    assert_eq!(analyse(&project).unwrap_err(), CalibrationError::NoTimes);
    assert!(project.mapping().is_ok(), "lengths need no time");
    // One every fifth of a second, and so 2 pixels in that time.
    project.filmed_at = Some(5.0);
    let analysis = analyse(&project).unwrap();
    assert!((analysis.rows[4].state.time - 0.8).abs() < 1e-12);
    let speed = analysis.rows[4].state.velocity.unwrap().x;
    assert!((speed.value - 10.0).abs() < 1e-9, "{speed:?}");
    assert!(analysis.speed_doubt.is_none());
    assert!(
        !analysis
            .notes
            .iter()
            .any(|note| note.contains("does not say how fast"))
    );

    let mut one = marked(&folder.0, 1);
    one.filmed_at = Some(5.0);
    assert_eq!(analyse(&one).unwrap_err(), CalibrationError::OnePicture);
}

/// The corner of a film has the time in it, but not one that nobody has typed.
#[test]
fn a_film_of_pictures_shows_only_times_that_were_typed() {
    let folder = Folder::new("film");
    let size = (320, 240);
    let files: Vec<PathBuf> = (1..=4)
        .map(|i| match i {
            // Its place in the film is empty.
            3 => folder.put("still 3.png", b"no picture"),
            _ => folder.put(&format!("still {i}.png"), &png(100, size)),
        })
        .collect();
    let video = open(&files).unwrap();
    let mut project = Project::of(&video);
    let corner = |project: &Project, name: &str| {
        let film = Film {
            project: project.clone(),
            tracks: Vec::new(),
            range: ClipRange {
                start: 0,
                end: 3,
                step: NonZeroUsize::MIN,
            },
            ring: [255, 0, 0],
            axes: false,
            words: true,
            drawings: Vec::new(),
        };
        let path = folder.0.join(name);
        film.write(&video, &path, &Stop::default(), |_| {}).unwrap();
        let film = Video::open(&path).unwrap();
        let first = film.frames(0, Picture::Yuv).unwrap().next();
        let first = first.unwrap().unwrap();
        let rows = first.data.chunks(first.width).take(24);
        let corner: Vec<u8> = rows.flat_map(|row| row[..60].to_vec()).collect();
        let (dark, light) = (corner.iter().min(), corner.iter().max());
        light.unwrap() - dark.unwrap()
    };
    assert!(corner(&project, "untimed.mp4") < 20);
    project.filmed_at = Some(20.0);
    assert!(corner(&project, "timed.mp4") > 60);
}

/// Nobody took 40 pictures between 12:00:59 and 12:01:00.
#[test]
fn times_of_day_in_names_are_not_taken_for_numbers_of_pictures() {
    let folder = Folder::new("times of day");
    let put = |time: u32| folder.put(&format!("IMG_20240101_{time}.png"), &png(90, SIZE));
    let files = [120_057, 120_058, 120_059, 120_100].map(put);
    let whole = offer(std::slice::from_ref(&folder.0));
    let why = whole.runs[0].problem.as_ref().unwrap();
    assert!(why.contains("times of day"), "{why}");
    // Within a minute there is no harm, but across two there is.
    let some = offer(&files[..3]);
    assert_eq!(some.chosen.unwrap().problem, None);
    let some = offer(&files[1..]).chosen.unwrap();
    assert!(some.problem.unwrap().contains("times of day"));
    // Once others show that it is a count, a few of them may look like times.
    put(120_060);
    let some = offer(&files[1..]);
    assert_eq!(some.runs[0].problem, None);
    assert_eq!(some.chosen.unwrap().problem, None);
}

#[test]
fn trials_are_offered_apart_and_together() {
    let folder = Folder::new("trials");
    for trial in 1..=5 {
        for i in 1..=4 {
            folder.put(&format!("trial{trial}_{i}.png"), &png(90, SIZE));
        }
    }
    let one = offer(&[folder.0.join("trial1_2.png")]);
    let runs: Vec<_> = one.runs.iter().map(|run| names(&run.files)).collect();
    let apart = [
        "trial1_1.png",
        "trial1_2.png",
        "trial1_3.png",
        "trial1_4.png",
    ];
    assert_eq!(runs[0], apart);
    assert_eq!(runs[1].len(), 5);
    assert_eq!(runs.len(), 2);
    // Several can belong to one of them only.
    let two = offer(&[1, 2].map(|i| folder.0.join(format!("trial1_{i}.png"))));
    assert_eq!(two.runs.len(), 1);
    assert_eq!(names(&two.runs[0].files), apart);
    let all = offer(std::slice::from_ref(&folder.0));
    assert_eq!(names(&all.runs[0].files), apart);
    assert!(all.notes.is_empty(), "{:?}", all.notes);
}

#[test]
fn what_is_seen_through_is_white() {
    let folder = Folder::new("seen through");
    let mut data = Vec::new();
    let mut to = png::Encoder::new(&mut data, SIZE.0, SIZE.1);
    to.set_color(png::ColorType::Rgba);
    to.set_depth(png::BitDepth::Eight);
    let mut to = to.write_header().unwrap();
    // Black that cannot be seen on the left, and half seen on the right.
    let row = [[0, 0, 0, 0].repeat(17), [0, 0, 0, 128].repeat(17)].concat();
    to.write_image_data(&row.repeat(18)).unwrap();
    to.finish().unwrap();
    let video = open(&[folder.put("a.png", &data)]).unwrap();
    let frame = video
        .frames(0, Picture::Yuv)
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let row = &frame.data[9 * 34..][..34];
    assert!(is_near(row[4], 235), "{row:?}");
    assert!(is_near(row[30], video_grey(127)), "{row:?}");
}

/// Two ways to one file. On Windows and macOS capitals are another.
#[test]
fn one_file_named_in_two_ways_is_one_picture() {
    let folder = Folder::new("two ways");
    let small = folder.put("img_1.png", &png(90, SIZE));
    folder.put("img_2.png", &png(90, SIZE));
    let large = folder.0.join("IMG_1.PNG");
    if large.exists() {
        let offer = offer(&[large, small.clone()]);
        assert_eq!(names(&offer.runs[0].files), ["img_1.png", "img_2.png"]);
        assert_eq!(names(&offer.chosen.unwrap().files), ["img_1.png"]);
    }
    #[cfg(unix)]
    {
        let link = folder.0.join("link");
        std::os::unix::fs::symlink(&folder.0, &link).unwrap();
        let offer = offer(&[small.clone(), link.join("img_1.png")]);
        assert_eq!(offer.runs[0].files.len(), 2);
        assert_eq!(offer.chosen.unwrap().files, [small]);
    }
}

#[test]
fn a_project_can_do_without_a_picture_that_is_gone() {
    let folder = Folder::new("one is gone");
    for n in 1..=5 {
        folder.put(&format!("a{n:02}.png"), &png(40 * n, SIZE));
    }
    let video = open(&offer(std::slice::from_ref(&folder.0)).runs[0].files).unwrap();
    let project = Project::of(&video);
    // Also the first, which the project is named after.
    for gone in ["a01.png", "a03.png"] {
        fs::remove_file(folder.0.join(gone)).unwrap();
    }
    let one = folder.0.join(&project.clip.name);
    let why = project.pictures_like(&one).unwrap_err().to_string();
    assert!(why.contains("Missing: 1, 3."), "{why}");
    let left = open(&project.some_pictures_like(&one).unwrap()).unwrap();
    project.clip.check(&left).unwrap();
    assert_eq!(left.numbered(), video.numbered());
    let (all, missing) = seen(&left, 0);
    let places: Vec<usize> = all.iter().map(|(place, ..)| *place).collect();
    assert_eq!((places, missing), (vec![1, 3, 4], 2));
    let elsewhere = Folder::new("none is there");
    assert!(
        project
            .some_pictures_like(&elsewhere.0.join("a01.png"))
            .is_err()
    );
}

/// More of them than ffmpeg looks at before it begins.
#[test]
fn many_damaged_pictures_do_not_hide_the_good_ones() {
    let folder = Folder::new("many damaged");
    let photo = photo(None, (400, 400));
    // Cut off half way, after a long note.
    let note = [&[0xff, 0xef, 0xff, 0xff][..], &[0; 0xfffd]].concat();
    let half = [&photo[..2], &note.repeat(3), &photo[2..photo.len() / 2]].concat();
    let data = |n| if n % 58 == 0 { &photo } else { &half };
    let files = (0..60).map(|n| folder.put(&format!("{n}.jpg"), data(n)));
    let video = open(&files.collect::<Vec<_>>()).unwrap();
    for (start, count) in [(0, 2), (1, 1), (59, 0)] {
        let (all, missing) = seen(&video, start);
        assert_eq!((all.len(), missing), (count, 60 - start - count), "{start}");
    }
}
