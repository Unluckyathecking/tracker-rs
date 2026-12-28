//! From a clip and a click to marks.

use std::path::PathBuf;
use std::sync::Arc;
use tracker_core::demo;
use tracker_core::follow::{self, Circle, FollowError, GIVE_UP, Run, Step, Target};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Guess, Miss, Object};
use tracker_core::video::{
    Codec, Frames, Picture, Ratio, Source, Times, Video, VideoError, encode,
};

/// A folder of its own for each test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("follow-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn demo(&self) -> Video {
        let path = self.0.join("throw.mp4");
        demo::write(&path).unwrap();
        Video::open(&path).unwrap()
    }

    /// A ball that rolls along until frame `gone`, then is not there.
    fn rolling(&self, frames: u64, gone: u64) -> Video {
        let path = self.0.join("rolling.mkv");
        let pictures = (0..frames).map(|k| {
            let x = if k < gone { rolled(k).x } else { -500.0 };
            ball(x, k)
        });
        encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
        Video::open(&path).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ball(x: f64, seed: u64) -> Yuv {
    let pose = Pose {
        centre: Point::new(x, 200.0),
        angle: 0.0,
    };
    Scene::default().render(pose, seed)
}

fn rolled(frame: u64) -> Point {
    Point::new(100.0 + 5.0 * frame as f64, 200.0)
}

fn click(at: Point) -> Target {
    Target { at, radius: None }
}

fn chosen(outline: &Object) -> Target {
    Target {
        at: outline.centre,
        radius: Some(outline.radius),
    }
}

fn empty(video: &Video) -> Project {
    Project {
        objects: vec![TrackedObject::new("Ball")],
        ..Project::new(Clip::of(video))
    }
}

/// Tracking can start again anywhere, however the ball is turned there. In its middle one
/// click is enough. A little off, the click can be at the edge of the ball's marking, and
/// then the ball is offered first.
#[test]
fn a_click_on_the_sample_finds_the_ball_or_offers_it_first() {
    let folder = Folder::new("anywhere");
    let video = folder.demo();
    let mut asked = 0;
    for (k, frame) in video.frames(0, Picture::Yuv).unwrap().enumerate() {
        let image = frame.unwrap().into_yuv().unwrap();
        if k % 3 != 2 {
            continue;
        }
        let ball = demo::pixel(demo::time(k));
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.5), (0.5, 1.0), (0.0, -1.0)] {
            let away = Point::new(x, y);
            let first = match Object::guess(&image, ball + away) {
                Guess::Clear(object) => object,
                Guess::Unclear(all) if away != Point::default() => {
                    asked += 1;
                    all[0]
                }
                other => panic!("{k}, {away:?}: {other:?}"),
            };
            assert!(
                first.centre.distance(ball) < 0.5,
                "{k}, {away:?}: {first:?}"
            );
        }
    }
    println!("PASSMARK clicks 1 px off on the sample: {asked} of 80 asked");
    assert!(asked < 20);
}

#[test]
fn a_thrown_ball_is_followed_from_a_rough_click() {
    let folder = Folder::new("throw");
    let video = folder.demo();
    let mut project = empty(&video);
    // This lands on a marking, so it asks, and offers the ball first.
    let rough = click(demo::pixel(0.0) + Point::new(4.0, -3.0));
    let Some(FollowError::Unclear(choices)) = Run::start(&video, 0, usize::MAX, rough, 7).err()
    else {
        panic!("it did not ask");
    };
    assert!((choices[0].radius - 14.0).abs() < 1.0, "{choices:?}");
    let target = chosen(&choices[0]);
    for step in Run::start(&video, 0, usize::MAX, target, 7).unwrap() {
        project.record(0, &step.unwrap());
    }
    let ball = &project.objects[0];
    assert!(ball.missed.is_empty());
    assert_eq!(ball.marks.len(), demo::FRAMES);
    let first = ball.marks[&0];
    assert_eq!(first.cov, Cov2::default());
    for (frame, mark) in &ball.marks {
        assert_eq!(mark.run, Some(7));
        let truth = demo::pixel(demo::time(*frame)) - demo::pixel(0.0);
        let off = (mark.pixel - first.pixel).distance(truth);
        assert!(off < 0.25, "frame {frame} is {off} px out");
        assert!((mark.time - demo::time(*frame)).abs() < 0.001);
    }
}

#[test]
fn each_step_brings_the_picture_it_searched() {
    let folder = Folder::new("pictures");
    let video = folder.rolling(6, 6);
    let run = Run::start(&video, 2, 4, click(rolled(2)), 0).unwrap();
    let steps: Vec<Step> = run.map(Result::unwrap).collect();
    assert_eq!(steps.iter().map(|s| s.frame).collect::<Vec<_>>(), [2, 3, 4]);
    for (step, frame) in steps.iter().zip(video.frames(2, Picture::Yuv).unwrap()) {
        assert_eq!(Some(&step.picture), frame.unwrap().into_yuv().as_ref());
    }
}

#[test]
fn it_stops_soon_after_the_object_has_gone_and_keeps_the_misses() {
    let folder = Folder::new("gone");
    let video = folder.rolling(40, 10);
    let mut project = empty(&video);
    let mut run = Run::start(&video, 0, usize::MAX, click(rolled(0)), 0).unwrap();
    for step in run.by_ref() {
        project.record(0, &step.unwrap());
    }
    assert!(run.gave_up());
    let ball = &project.objects[0];
    assert!(ball.marks.keys().copied().eq(0..10));
    assert!(ball.missed.iter().copied().eq(10..10 + GIVE_UP));
}

fn step(frame: usize, found: Result<Mark, Miss>) -> Step {
    Step {
        frame,
        found,
        end: 9,
        picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
        slid: None,
        block: None,
    }
}

/// A mark as tracking makes it, or as a click does if `sigma` is zero.
fn tracked(frame: usize, run: u32, sigma: f64) -> Mark {
    Mark {
        cov: Cov2::round(sigma),
        run: Some(run),
        ..Mark::by_hand(frame as f64 / 30.0, Point::new(9.0, 9.0), 4.0)
    }
}

#[test]
fn tracking_again_clears_old_tracking_ahead_but_nothing_put_by_hand() {
    let folder = Folder::new("again");
    let mut project = empty(&folder.rolling(14, 14));
    for frame in (0..10).chain(11..13) {
        let sigma = if frame == 0 { 0.0 } else { 0.1 };
        project.record(0, &step(frame, Ok(tracked(frame, 0, sigma))));
    }
    for frame in [8, 10, 13] {
        project.record(0, &step(frame, Err(Miss::Unlike)));
    }
    let by_hand = |frame: usize| Mark::by_hand(frame as f64 / 30.0, Point::new(5.0, 5.0), 4.0);
    for frame in [3, 5, 6] {
        project.put(0, frame, by_hand(frame));
    }
    // A new click on a place put by hand. The run goes over two others and a gap,
    // then stops at frame 7, though it might have gone on to frame 9.
    let found = [
        Ok(tracked(3, 1, 0.0)),
        Ok(tracked(4, 1, 0.1)),
        Ok(tracked(5, 1, 0.1)),
        Err(Miss::Unlike),
        Err(Miss::Unlike),
    ];
    for (frame, found) in (3..).zip(found) {
        project.record(0, &step(frame, found));
    }
    let object = &project.objects[0];
    let runs: Vec<(usize, Option<u32>)> = object.marks.iter().map(|(f, m)| (*f, m.run)).collect();
    let expected = [
        (0, Some(0)),
        (1, Some(0)),
        (2, Some(0)),
        (3, Some(1)),
        (4, Some(1)),
        (5, None),
        (6, None),
        (11, Some(0)),
        (12, Some(0)),
    ];
    assert_eq!(runs, expected);
    assert_eq!(object.marks[&5], by_hand(5));
    assert_eq!(project.zero().time, 0.0);
    assert_eq!(object.missed, [7, 10, 13].into());
}

#[test]
fn two_places_that_look_equally_right_stop_it_until_a_new_click() {
    let folder = Folder::new("tied");
    let path = folder.0.join("twins.mkv");
    // The left half of one picture beside the right half of another.
    let twins = |k: u64| {
        let (left, right) = (ball(280.0, k), ball(360.0, k));
        let mut data = left.data;
        for row in 0..480 {
            let half = row * 640 + 320..(row + 1) * 640;
            data[half.clone()].copy_from_slice(&right.data[half]);
        }
        Yuv::new(640, 480, data).unwrap()
    };
    let pictures = (0..20).map(|k| if k < 3 { ball(320.0, k) } else { twins(k) });
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    let video = Video::open(&path).unwrap();
    let mut project = empty(&video);
    let mut run = Run::start(&video, 0, 19, click(Point::new(320.0, 200.0)), 0).unwrap();
    let steps: Vec<Step> = run.by_ref().map(Result::unwrap).collect();
    assert!(run.gave_up());
    assert_eq!(steps.len(), 3 + GIVE_UP);
    for step in &steps[3..] {
        assert_eq!(step.found, Err(Miss::Tied), "frame {}", step.frame);
        project.record(0, step);
    }
    assert!(project.objects[0].missed.iter().copied().eq(3..13));
    // Clicking one of them settles it.
    let at = click(Point::new(360.0, 200.0));
    let again = Run::start(&video, 13, 19, at, 1).unwrap();
    assert!(again.map(Result::unwrap).all(|step| step.found.is_ok()));
}

/// A clip in which one picture cannot be decoded.
#[derive(Debug)]
struct Damaged {
    whole: Video,
    lost: usize,
}

impl Source for Damaged {
    fn frames(&self, _: &Video, start: usize, picture: Picture) -> Result<Frames, VideoError> {
        let lost = self.lost;
        let frames = self.whole.frames(start, picture)?;
        Ok(Frames::new(
            frames.filter(move |f| !matches!(f, Ok(f) if f.index == lost)),
        ))
    }
}

#[test]
fn a_click_is_never_moved_to_another_picture() {
    let folder = Folder::new("damaged");
    let whole = folder.rolling(6, 6);
    let base = Ratio { top: 1, bottom: 30 };
    let times = Times::new(base, (0..6).collect()).unwrap();
    let size = (whole.width, whole.height);
    let source = Arc::new(Damaged { whole, lost: 2 });
    let video = Video::new("damaged.mkv".into(), size, times, source);
    let start = |frame: usize| {
        let target = click(rolled(frame as u64));
        Run::start(&video, frame, usize::MAX, target, 0)
    };
    let why = start(2).err().unwrap();
    assert!(matches!(why, FollowError::NoPicture(2)), "{why}");
    assert!(matches!(start(9), Err(FollowError::NoPicture(9))));
    // It does not matter further on.
    let frames: Vec<usize> = start(1).unwrap().map(|s| s.unwrap().frame).collect();
    assert_eq!(frames, [1, 3, 4, 5]);
}

#[test]
fn the_last_frame_cannot_come_before_the_first() {
    let folder = Folder::new("order");
    let video = folder.rolling(6, 6);
    let run = |end| Run::start(&video, 3, end, click(rolled(3)), 0);
    assert!(matches!(run(2), Err(FollowError::Order)));
    assert_eq!(run(3).unwrap().count(), 1);
}

#[test]
fn clicks_that_cannot_work_say_why() {
    let folder = Folder::new("clicks");
    let path = folder.0.join("blank.mkv");
    let grey = Yuv::new(320, 240, vec![128; Yuv::byte_len(320, 240)]).unwrap();
    encode(&path, 30.0, Codec::Lossless, None, vec![grey; 2]).unwrap();
    let video = Video::open(&path).unwrap();
    let refused = |x: f64, radius| {
        let at = Point::new(x, 100.0);
        Run::start(&video, 0, 1, Target { at, radius }, 0).err()
    };
    assert!(matches!(refused(900.0, None), Some(FollowError::Outside)));
    assert!(matches!(
        refused(f64::NAN, None),
        Some(FollowError::Outside)
    ));
    assert!(matches!(refused(100.0, None), Some(FollowError::Nothing)));
    for radius in [0.0, -3.0, f64::NAN, f64::INFINITY] {
        let why = refused(100.0, Some(radius));
        assert!(matches!(why, Some(FollowError::Radius)), "{radius}");
    }
}

/// Windows refuses to rename a file that another program still has open.
#[test]
fn the_clip_is_free_again_as_soon_as_following_ends() {
    let folder = Folder::new("free");
    let video = folder.demo();
    let run = Run::start(&video, 0, 5, click(demo::pixel(0.0)), 0).unwrap();
    assert_eq!(run.count(), 6);
    std::fs::rename(&video.path, folder.0.join("moved.mp4")).unwrap();
}

/// A ball rolling in front of a board that stands out as much as it does.
fn before_a_board(frame: u64) -> Yuv {
    let (board, ball) = (Point::new(170.0, 150.0), rolled(frame));
    let (width, height) = (480, 360);
    let mut data: Vec<u8> = (0..width * height)
        .map(|k| Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5))
        .map(|p| match p {
            _ if p.distance(ball) < 18.0 => 250,
            _ if p.distance(board) < 110.0 => 170,
            _ => 100,
        })
        .collect();
    data.resize(Yuv::byte_len(width, height), 128);
    Yuv::new(width, height, data).unwrap()
}

#[test]
fn nothing_is_followed_until_the_user_has_said_which_object() {
    let folder = Folder::new("unclear");
    let path = folder.0.join("board.mkv");
    encode(
        &path,
        30.0,
        Codec::Lossless,
        None,
        (0..6).map(before_a_board),
    )
    .unwrap();
    let video = Video::open(&path).unwrap();
    let mut project = empty(&video);
    let follow = |project: &mut Project, target| -> Result<(), FollowError> {
        for step in Run::start(&video, 0, usize::MAX, target, 0)? {
            project.record(0, &step?);
        }
        Ok(())
    };
    let Err(FollowError::Unclear(choices)) = follow(&mut project, click(rolled(0))) else {
        panic!("it did not ask");
    };
    assert_eq!(project, empty(&video));
    let ball = choices.iter().find(|o| o.radius < 25.0).unwrap();
    assert!(choices.iter().any(|o| o.radius > 80.0), "{choices:?}");

    // The choice is used exactly as it was offered.
    follow(&mut project, chosen(ball)).unwrap();
    let marks = &project.objects[0].marks;
    assert_eq!(
        (marks[&0].pixel, marks[&0].radius),
        (ball.centre, ball.radius)
    );
    assert_eq!(marks.len(), 6);
    assert!(marks[&5].pixel.distance(rolled(5)) < 1.0);
}

/// Something clear in the frame that was clicked, and gone in the next.
#[test]
fn a_click_that_led_nowhere_leaves_no_mark() {
    let folder = Folder::new("nowhere");
    let path = folder.0.join("gone.mkv");
    let grey = Yuv::new(480, 360, vec![100; Yuv::byte_len(480, 360)]).unwrap();
    let pictures = std::iter::once(before_a_board(0)).chain(vec![grey; 12]);
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    let video = Video::open(&path).unwrap();
    let mut project = empty(&video);
    let target = Target {
        at: rolled(0),
        radius: Some(18.0),
    };
    let mut run = Run::start(&video, 0, usize::MAX, target, 0).unwrap();
    for step in run.by_ref() {
        project.record(0, &step.unwrap());
    }
    assert!(run.gave_up() && run.led_nowhere());
    let taken = project.take_back_click(0, 0).unwrap();
    assert_eq!((taken.pixel, taken.radius), (rolled(0), 18.0));
    assert!(project.objects[0].marks.is_empty());
    assert_eq!(project.take_back_click(0, 0), None);
}

/// The places found are not kept where the user has put some, but the click was right.
#[test]
fn a_click_that_led_to_places_put_by_hand_stays() {
    let folder = Folder::new("stays");
    let video = folder.rolling(20, 4);
    let mut project = empty(&video);
    for frame in 1..4 {
        let time = frame as f64 / 30.0;
        project.put(0, frame, Mark::by_hand(time, rolled(frame as u64), 14.0));
    }
    let mut run = Run::start(&video, 0, usize::MAX, click(rolled(0)), 0).unwrap();
    for step in run.by_ref() {
        project.record(0, &step.unwrap());
    }
    assert!(run.gave_up() && !run.led_nowhere());
    let of_run = project.objects[0]
        .marks
        .values()
        .filter(|m| m.run == Some(0));
    assert_eq!(of_run.count(), 1);
    // Only a click is ever taken away.
    assert_eq!(project.take_back_click(0, 2), None);
    assert_eq!(project.objects[0].marks.len(), 4);
}

#[test]
fn a_click_in_the_last_frame_did_not_lead_nowhere() {
    let folder = Folder::new("last");
    let video = folder.rolling(3, 3);
    let mut run = Run::start(&video, 2, usize::MAX, click(rolled(2)), 0).unwrap();
    assert_eq!(run.by_ref().count(), 1);
    assert!(!run.led_nowhere());
}

/// The circle that was on show is the one that is followed, whoever put it there.
#[test]
fn a_circle_on_show_is_followed_as_it_is() {
    let folder = Folder::new("shown");
    let video = folder.rolling(6, 6);
    let picture = ball(rolled(0).x, 0);
    let Guess::Clear(found) = Object::guess(&picture, rolled(0)) else {
        panic!("the ball is clear");
    };
    let centre = rolled(0) + Point::new(2.0, 0.0);
    let circles = [
        (Circle::Found(found), found.centre, found.radius),
        (
            Circle::Drawn {
                centre,
                radius: 9.0,
            },
            centre,
            9.0,
        ),
    ];
    for (circle, centre, radius) in circles {
        let mut run = Run::start_on(&video, 0, usize::MAX, circle, 0).unwrap();
        let first = run.next().unwrap().unwrap().found.unwrap();
        assert_eq!((first.pixel, first.radius), (centre, radius));
        assert!(run.all(|step| step.unwrap().found.is_ok()), "{circle:?}");
    }
    let start = |centre, radius| {
        let circle = Circle::Drawn { centre, radius };
        Run::start_on(&video, 0, usize::MAX, circle, 0).err()
    };
    let outside = start(Point::new(-1.0, 5.0), 9.0);
    assert!(matches!(outside, Some(FollowError::Outside)));
    assert!(matches!(start(centre, 0.0), Some(FollowError::Radius)));
}

/// Several in one pass give the same as each on its own, and one outside the picture gives none.
#[test]
fn several_circles_are_followed_together() {
    let folder = Folder::new("together");
    let video = folder.rolling(30, 20);
    let radius = Scene::default().radius;
    let outside = Point::new(-500.0, 60.0);
    let from = |at: Point| (at, radius);
    let all = [from(rolled(3)), from(outside), from(rolled(3))];
    let marks = follow::together(&video, (3, 29), &all, 0, &|| true).unwrap();
    assert_eq!(marks.len(), 3);
    assert_eq!(marks[0], marks[2]);
    let frames: Vec<usize> = marks[0].keys().copied().collect();
    assert_eq!(frames, (3..20).collect::<Vec<_>>());
    for (frame, mark) in &marks[0] {
        let off = mark.pixel.distance(rolled(*frame as u64));
        assert!(off < 0.3, "{off} in {frame}");
    }
    assert!(marks[1].is_empty(), "{:?}", marks[1]);

    let alone = follow::together(&video, (3, 29), &all[..1], 0, &|| true).unwrap();
    assert_eq!(alone[0], marks[0]);
    let ends = follow::together(&video, (3, 9), &all[..1], 0, &|| true).unwrap();
    assert_eq!(ends[0].keys().next_back(), Some(&9));
    let far = follow::together(&video, (900, 910), &all, 0, &|| true);
    assert!(matches!(far, Err(FollowError::NoPicture(900))), "{far:?}");
}
