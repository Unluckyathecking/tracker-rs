//! Clicks on the object that lead no further.

use super::*;
use gap::Gap;
use tracker_app::model::{Engine, Job, News};
use tracker_core::follow;
use tracker_core::geom::Cov2;
use tracker_core::image::Yuv;
use tracker_core::project::Mark;

/// The gap in the clip is before this frame.
pub const START: usize = gap::MISSING + 1;
pub const BALL: Point = Point { x: 30.0, y: 20.0 };

/// Answers one click after another: with how many frames the object is found in, from
/// the one that was clicked, or with why it cannot be followed at all.
struct Stuck {
    clip: Gap,
    answers: Vec<Result<usize, &'static str>>,
    news: Vec<News>,
}

impl Stuck {
    fn new(answers: &[Result<usize, &'static str>]) -> Self {
        Self {
            clip: Gap::new(),
            answers: answers.iter().rev().copied().collect(),
            news: Vec::new(),
        }
    }
}

impl Engine for Stuck {
    fn start(&mut self, job: Job) {
        let Job::Follow { start, target, run } = job else {
            return self.clip.start(job);
        };
        let found = match self.answers.pop().expect("no more clicks") {
            Ok(found) => found,
            Err(why) => return self.news.push(News::FollowingFailed(why.into())),
        };
        let mark = |frame| Mark {
            cov: Cov2::round(if frame == start { 0.0 } else { 0.02 }),
            run: Some(run),
            ..Mark::by_hand(frame as f64 / 25.0, target.at, 5.0)
        };
        let step = |frame| {
            News::Step(follow::Step {
                frame,
                found: (frame < start + found)
                    .then(|| mark(frame))
                    .ok_or(Miss::Unlike),
                end: gap::FRAMES - 1,
                picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
            })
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
    let mut person = Person::with(size, Box::new(Stuck::new(answers)));
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    for _ in 0..START {
        person.press(Key::ArrowRight);
    }
    person
}

pub fn click_the_ball(person: &mut Person<'_>) {
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    person.click_on_video(BALL);
    person.wait("tracking to end", |p| p.session().is_settled());
}

/// The one obvious next thing to press is higher than the other buttons.
fn is_main(person: &Person<'_>, name: &str) -> bool {
    person.window.get_by_label(name).rect().height() > 33.0
}

fn frames(person: &Person<'_>) -> Vec<usize> {
    person.session().object().marks.keys().copied().collect()
}

#[test]
fn marking_by_hand_comes_first_after_a_click_that_finds_no_more() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_at_start(size, &[Ok(3), Ok(1)]);
        click_the_ball(&mut person);
        assert_eq!(person.session().frame(), START + 3);
        assert!(!is_main(&person, "Mark by hand"), "at {size}");
        assert!(!person.sees("That click found no more points."));

        click_the_ball(&mut person);
        assert!(person.sees("Tracking stopped at"), "at {size}");
        assert!(person.sees("That click found no more points."), "at {size}");
        assert!(is_main(&person, "Mark by hand"), "at {size}");
        for name in ["Track it", "Finish here"] {
            person.find(name);
        }
        let so_far: Vec<usize> = (START..START + 4).collect();
        assert_eq!(frames(&person), so_far);

        person.click("Mark by hand");
        assert_eq!(person.session().aim(), Aim::Object(Tool::Mark));
        assert_eq!(person.session().frame(), START + 4);
        assert_eq!(frames(&person), so_far);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.click_on_video(BALL);
        assert_eq!(frames(&person).len(), so_far.len() + 1);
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
    let mut person = person_at_start(LAPTOP, &[Ok(1), Err("Nothing stands out there.")]);
    click_the_ball(&mut person);
    person.press(Key::ArrowRight);
    person.press(Key::ArrowRight);
    let frame = person.session().frame();
    assert_eq!(frame, START + 3);
    click_the_ball(&mut person);
    person.click("Mark by hand");
    assert_eq!(person.session().frame(), frame);
    assert_eq!(frames(&person), [START]);
}
