//! Clicks on the object that lead no further.

use super::*;
use eframe::egui::accesskit::Live;
use egui_kittest::kittest::{AccessKitNode, NodeT};
use gap::Gap;
use to_check::confirm_all;
use tracker_app::model::{Engine, Job, News};
use tracker_core::follow::{self, Circle, IF_BLURRED, TAKEN_BACK};
use tracker_core::geom::Cov2;
use tracker_core::image::Yuv;
use tracker_core::project::Mark;
use tracker_core::track::{Guess, Object};

/// The gap in the clip is before this frame.
pub const START: usize = gap::MISSING + 1;
pub const BALL: Point = Point { x: 30.0, y: 20.0 };

/// Answers one click after another: with how many frames the object is found in, from
/// the one that was clicked, or with why it cannot be followed at all.
struct Stuck {
    clip: Gap,
    answers: Vec<Result<usize, &'static str>>,
    news: Vec<News>,
    /// How far the object has moved so many frames after the click.
    moved: fn(f64) -> Point,
    why: Miss,
}

impl Stuck {
    fn new(answers: &[Result<usize, &'static str>]) -> Self {
        Self {
            clip: Gap::new(),
            answers: answers.iter().rev().copied().collect(),
            news: Vec::new(),
            moved: |_| Point::new(0.0, 0.0),
            why: Miss::Unlike,
        }
    }
}

impl Engine for Stuck {
    fn start(&mut self, job: Job) {
        let (start, end, circle, run) = match job {
            Job::Look { request, at, .. } => {
                let guess = Guess::Clear(Object {
                    centre: at,
                    radius: 5.0,
                    plane: 0,
                });
                return self.news.push(News::Looked { request, guess });
            }
            Job::Follow {
                start,
                end,
                circle,
                run,
            } => (start, end, circle, run),
            other => return self.clip.start(other),
        };
        let (Circle::Found(Object { centre, .. }) | Circle::Drawn { centre, .. }) = circle;
        let found = match self.answers.pop().expect("no more clicks") {
            Ok(found) => found,
            Err(why) => return self.news.push(News::FollowingFailed(why.into())),
        };
        let (moved, why) = (self.moved, self.why);
        let mark = |frame| Mark {
            cov: Cov2::round(if frame == start { 0.0 } else { 0.02 }),
            run: Some(run),
            ..Mark::by_hand(
                frame as f64 / 25.0,
                centre + moved((frame - start) as f64),
                5.0,
            )
        };
        let step = |frame| {
            News::Step(Box::new(follow::Step {
                frame,
                found: (frame < start + found).then(|| mark(frame)).ok_or(why),
                end,
                picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
                slid: None,
                block: None,
            }))
        };
        // The last to come is the first in the list.
        self.news = [News::FollowingEnded]
            .into_iter()
            .chain((start..=start + found).rev().map(step))
            .collect();
    }

    fn news(&mut self) -> Option<News> {
        self.clip.news().or_else(|| self.news.pop())
    }
}

/// With the clip open at the frame where the object is first clicked.
pub fn person_at_start<'a>(size: Vec2, answers: &[Result<usize, &'static str>]) -> Person<'a> {
    person_with(size, Stuck::new(answers))
}

fn person_with<'a>(size: Vec2, engine: Stuck) -> Person<'a> {
    let mut person = Person::with(size, Box::new(engine));
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    for _ in 0..START {
        person.press(Key::ArrowRight);
    }
    person
}

pub fn click_the_ball(person: &mut Person<'_>) {
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    person.click_the_circle_at(BALL);
    person.wait("tracking to end", |p| p.session().is_settled());
}

/// The one obvious next thing to press is higher than the other buttons.
fn is_main(person: &Person<'_>, name: &str) -> bool {
    person.window.get_by_label(name).rect().height() > 33.0
}

fn frames(person: &Person<'_>) -> Vec<usize> {
    person.session().object().marks.keys().copied().collect()
}

fn assert_lost_at_once(person: &Person<'_>, so_far: &[usize]) {
    assert_eq!(frames(person), so_far);
    assert_eq!(person.session().frame(), START + 3);
    assert!(person.sees("Mark the object by hand in each frame instead."));
    assert!(person.sees(TAKEN_BACK));
    assert!(is_main(person, "Mark by hand"));
}

/// Nothing is kept of a click that leads nowhere, until the user says that it was right.
#[test]
fn marking_by_hand_comes_first_after_a_click_that_finds_no_more() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_at_start(size, &[Ok(3), Ok(1), Ok(1)]);
        click_the_ball(&mut person);
        assert_eq!(person.session().frame(), START + 3);
        assert!(!is_main(&person, "Mark by hand"), "at {size}");
        let so_far: Vec<usize> = (START..START + 3).collect();
        assert_eq!(frames(&person), so_far);

        click_the_ball(&mut person);
        assert_lost_at_once(&person, &so_far);
        // A circle can still be drawn.
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.drag_on_video(BALL, BALL + Point::new(6.0, 0.0));
        person.wait("tracking to end", |p| p.session().is_settled());
        assert_lost_at_once(&person, &so_far);

        person.click("Mark by hand");
        assert_eq!(person.session().aim(), Aim::Object(Tool::Mark));
        assert_eq!(person.session().frame(), START + 4);
        assert_eq!(frames(&person).len(), so_far.len() + 1);
        let mark = person.session().object().marks[&(START + 3)];
        assert!(mark.run.is_none() && mark.pixel.distance(BALL) < 0.5);
    }
}

/// The click was right, but on places that are known already.
#[test]
fn marking_by_hand_comes_first_after_a_click_on_what_was_found_before() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_at_start(size, &[Ok(3), Ok(2)]);
        click_the_ball(&mut person);
        assert!(!person.sees("That click found no more points."));
        let so_far = frames(&person);
        for _ in 0..2 {
            person.press(Key::ArrowLeft);
        }
        assert_eq!(person.session().frame(), START + 1);

        click_the_ball(&mut person);
        assert!(person.sees("Tracking stopped at"), "at {size}");
        assert!(person.sees("That click found no more points."), "at {size}");
        assert!(is_main(&person, "Mark by hand"), "at {size}");
        for name in ["Track it", "Finish here"] {
            person.find(name);
        }
        assert_eq!(person.session().frame(), START + 3);
        assert_eq!(frames(&person), so_far);

        person.click("Mark by hand");
        assert_eq!(person.session().aim(), Aim::Object(Tool::Mark));
        assert_eq!(frames(&person), so_far);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.click_on_video(BALL);
        assert_eq!(frames(&person).len(), so_far.len() + 1);
    }
}

/// In pixels a second, each second.
const FALL: f64 = 1000.0;

fn falling(person: &Person<'_>) -> Point {
    let clip = &person.session().clip;
    let t = clip.time(person.session().frame()) - clip.time(START);
    Point::new(30.0, 6.0 + FALL / 2.0 * t * t)
}

fn click_the_fall(person: &mut Person<'_>, beside: f64) {
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    let at = falling(person) + Point::new(beside, 0.0);
    person.click_on_video(at);
}

/// A small, fast ball. The first click is as good as any other.
#[test]
fn a_fall_that_cannot_be_followed_is_marked_with_one_click_a_frame() {
    for is_right in [true, false] {
        let mut person = person_at_start(LAPTOP, &[Ok(1)]);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        let beside = if is_right { 0.0 } else { 25.0 };
        let at = falling(&person) + Point::new(beside, 0.0);
        person.click_the_circle_at(at);
        person.wait("tracking to end", |p| p.session().is_settled());
        for _ in 0..20 {
            person.window.step();
        }
        assert!(frames(&person).is_empty());

        if is_right {
            person.click("Mark by hand");
        } else {
            click_the_fall(&mut person, 0.0);
        }
        for frame in START + 1..gap::FRAMES {
            assert_eq!(person.session().frame(), frame);
            click_the_fall(&mut person, 0.0);
        }
        assert_eq!(frames(&person), Vec::from_iter(START..gap::FRAMES));
        let marks = &person.session().object().marks;
        assert!(marks.values().all(|m| (m.pixel.x - 30.0).abs() < 0.5));
        person.click("Parabola");
        let (_, fit) = person.session().fit().expect("a curve was chosen");
        let found = fit.as_ref().expect("it fits").parameters[2].value;
        assert!((found.abs() / FALL - 1.0).abs() < 0.05, "{found}");
    }
}

#[test]
fn marking_by_hand_comes_first_after_a_click_that_is_refused() {
    const WHY: &str = "Nothing stands out there.";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_at_start(size, &[Err(WHY)]);
        click_the_ball(&mut person);
        assert!(person.sees(WHY), "at {size}");
        assert!(is_main(&person, "Mark by hand"), "at {size}");
        person.click("OK");
        assert!(person.sees("That click found no more points."), "at {size}");
        assert!(is_main(&person, "Mark by hand"), "at {size}");
        person.find("Track it");
        person.click("Mark by hand");
        assert_eq!(person.session().aim(), Aim::Object(Tool::Mark));
        assert_eq!(person.session().frame(), START, "at {size}");
        assert!(!person.sees(WHY));
    }
}

/// The user has moved on to where the object can be seen again.
#[test]
fn a_refused_click_leaves_its_frame_in_sight() {
    let mut person = person_at_start(LAPTOP, &[Ok(2), Err("Nothing stands out there.")]);
    click_the_ball(&mut person);
    person.press(Key::ArrowRight);
    let frame = person.session().frame();
    assert_eq!(frame, START + 3);
    click_the_ball(&mut person);
    person.click("Mark by hand");
    assert_eq!(person.session().frame(), frame);
    assert_eq!(frames(&person), [START, START + 1]);
}

/// Where the ball is clicked that then moves down and to the right.
const CORNER: Point = Point { x: 5.0, y: 4.0 };

/// Someone who follows it through six frames, until it is lost in the last one.
fn person_who_lost_it<'a>(size: Vec2, moved: fn(f64) -> Point, why: Miss) -> Person<'a> {
    let engine = Stuck {
        moved,
        why,
        ..Stuck::new(&[Ok(6)])
    };
    let mut person = person_with(size, engine);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    person.click_the_circle_at(CORNER);
    person.wait("tracking to end", |p| p.session().is_settled());
    let trouble = person.session().trouble().expect("it is lost");
    assert_eq!(trouble.frame, gap::FRAMES - 1);
    person
}

/// What helps against a blur comes after everything there is to do, and all of it shows.
/// A question is read out with its hint, so that text says it as well.
fn assert_ends_with_blur(person: &Person<'_>, what: &str) {
    let is_shown = |node: &AccessKitNode<'_>| {
        let says_it = node.value().is_some_and(|value| value.contains(IF_BLURRED));
        node.role() == Role::Label && node.live() != Live::Polite && says_it
    };
    let label = person.window.get_by(is_shown);
    let words = label.accesskit_node().value().unwrap_or_default();
    assert!(words.ends_with(IF_BLURRED), "{what}: {words}");
    let (told, all) = (label.rect(), person.window.ctx.content_rect());
    assert!(all.contains_rect(told), "{what}: {told:?}");
}

/// The graph as a pixel on the screen of the laptop, and the least it may be while tracking
/// is stopped.
fn assert_graph_has_room(person: &Person<'_>, size: Vec2, what: &str) {
    let least = if size == LAPTOP { 250.0 } else { 150.0 };
    let height = LAPTOP.x / size.x * person.graph_height();
    person::tell(&format!("GRAPH {height} at {size}, {what}"));
    assert!(height >= least, "{height} at {size}, {what}");
}

/// The last step is 12.8 pixels, and the radius is 5.
fn fast(frames: f64) -> Point {
    Point::new(8.0 * frames, 6.0 * frames + frames * (frames - 1.0) / 2.0)
}

#[test]
fn what_helps_against_a_blur_comes_after_the_places_to_check_and_leaves_room() {
    for (size, why) in [LAPTOP, LAPTOP_AT_200]
        .into_iter()
        .flat_map(|size| [Miss::Unlike, Miss::Vague].map(|why| (size, why)))
    {
        let mut person = person_who_lost_it(size, fast, why);
        assert_eq!(person.session().to_check().len(), 5);
        assert!(!person.sees(IF_BLURRED), "at {size}");
        assert_graph_has_room(&person, size, "to check");
        confirm_all(&mut person);
        // The last of them is on show, and has a point. On to where the object was lost.
        person.press(Key::ArrowRight);
        assert_eq!(person.session().frame(), gap::FRAMES - 1, "at {size}");
        for curve in [None, Some("Parabola"), Some("Straight line")] {
            if let Some(curve) = curve {
                person.click(curve);
            }
            let what = format!("{why:?}, {curve:?}");
            for name in ["Mark by hand", "Finish here"] {
                person.find(name);
            }
            assert_graph_has_room(&person, size, &what);
            assert_ends_with_blur(&person, &what);
        }
        person.click("Finish here");
        assert!(!person.sees(IF_BLURRED), "at {size}");
    }
}

#[test]
fn nothing_is_said_of_a_blur_after_a_slow_stop() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let slow = |frames| Point::new(4.0 * frames, 4.0 * frames);
        let person = person_who_lost_it(size, slow, Miss::Unlike);
        assert!(person.sees("Tracking stopped at"), "at {size}");
        assert!(!person.sees(IF_BLURRED), "at {size}");
    }
}

/// With points from before, the graph is there too.
#[test]
fn what_helps_against_a_blur_comes_last_after_a_click_that_finds_no_more() {
    for (size, why) in [LAPTOP, LAPTOP_AT_200]
        .into_iter()
        .flat_map(|size| [Miss::Edge, Miss::Tied, Miss::Unlike, Miss::Vague].map(|why| (size, why)))
    {
        let engine = Stuck {
            why,
            ..Stuck::new(&[Ok(3), Ok(1)])
        };
        let mut person = person_with(size, engine);
        click_the_ball(&mut person);
        click_the_ball(&mut person);
        assert!(person.sees(TAKEN_BACK));
        // Those of the first click can wait until this one is put right.
        assert_eq!(person.session().to_check(), [START + 1, START + 2]);
        let next = person.window.query_by_label("Next place to check");
        assert!(next.is_none(), "at {size}");
        person.find("Mark by hand");
        let what = format!("{why:?}, straight after the click");
        assert_graph_has_room(&person, size, &what);
        if matches!(why, Miss::Unlike | Miss::Vague) {
            assert_ends_with_blur(&person, &what);
        } else {
            assert!(!person.sees(IF_BLURRED), "{what}");
        }
    }
}
