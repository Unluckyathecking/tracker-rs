//! News that comes at an awkward moment.

use super::*;
use crate::gap::MISSING;
use std::cell::Cell;
use std::rc::Rc;
use tracker_app::model::{Engine, Job, News, Picture};
use tracker_core::image::Yuv;

/// A window that is covered, or late, takes in news without drawing. It hears of the
/// same clicks again when it draws.
#[test]
fn news_taken_in_without_drawing_does_not_make_an_early_click_count() {
    let mut person = marking();
    click(&mut person, HERE);
    let there = person.on_screen(THERE);
    for done in WAITING.take() {
        done();
    }
    sleep(Duration::from_millis(60));
    let ctx = person.window.ctx.clone();
    person.window.state_mut().exchange(&ctx);
    at_once(&mut person, clicking(there));
    person.look();
    assert_eq!(marked(&person), [0]);
    assert_eq!(lost(&person), 1);
}

/// The missing picture comes after all, once the test says so.
struct Late(Gap, Rc<Cell<bool>>);

impl Engine for Late {
    fn start(&mut self, job: Job) {
        self.0.start(job);
    }

    fn news(&mut self) -> Option<News> {
        if !self.1.take() {
            return self.0.news();
        }
        let data = vec![128; Yuv::byte_len(64, 48)];
        let image = Yuv::new(64, 48, data).unwrap();
        Some(News::Picture(Picture {
            frame: MISSING,
            image,
        }))
    }
}

#[test]
fn a_click_where_no_picture_was_does_not_count_for_one_that_comes_late() {
    let comes = Rc::new(Cell::new(false));
    let engine = Late(Gap::new(), Rc::clone(&comes));
    let mut person = Person::with(LAPTOP, Box::new(engine));
    person.window.state_mut().watch(slowly);
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click("Mark by hand");
    for at in [HERE, THERE] {
        draw(&mut person);
        click(&mut person, at);
    }
    draw(&mut person);
    assert_eq!(person.session().frame(), MISSING);
    let there = person.on_screen(THERE);
    comes.set(true);
    for lost_so_far in [1, 2] {
        at_once(&mut person, clicking(there));
        person.look();
        assert_eq!(marked(&person), [0, 1]);
        assert_eq!(lost(&person), lost_so_far);
    }
    draw(&mut person);
    click(&mut person, THERE);
    assert_eq!(marked(&person), [0, 1, 2]);
}
