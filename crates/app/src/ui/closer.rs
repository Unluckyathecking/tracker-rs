//! The enlarged picture for marking by hand.

use super::screen::Screen;
use super::view::View;
use crate::model::{Aim, Session, Tool};
use eframe::egui::Rect;
use tracker_core::geom::Point;

/// How many times to enlarge, if the next place of the object still shows then.
const TIMES: [f32; 2] = [3.0, 2.0];

/// How much further than last time the object may go. In a fall each step is longer
/// than the one before, but from the fourth on by less than this.
const GROWTH: f64 = 1.4;

/// What the picture is enlarged for. A click changes the marks before the next picture
/// comes, and the one on show has to stay where it is until then.
#[derive(Debug, Default)]
pub struct Closer {
    /// The frame, and whether it was to be enlarged.
    was: Option<(usize, bool)>,
    /// A place, and how far from it the object may be, in pixels of the video.
    near: Option<(Point, f64)>,
}

/// Where to show the video in this space. While marking by hand it is enlarged around
/// the mark nearest in time, as soon as it is known how fast the object moves. The whole
/// picture comes back by itself after a frame without a mark.
pub fn view(space: Rect, session: &Session, screen: &mut Screen) -> View {
    let whole = View::fit(space, &session.clip);
    let Some(frame) = screen.shown() else {
        return whole;
    };
    let is_marking = session.aim() == Aim::Object(Tool::Mark) && session.is_settled();
    let now = (frame, is_marking && !screen.is_whole);
    let closer = &mut screen.closer;
    if closer.was != Some(now) {
        closer.was = Some(now);
        closer.near = if now.1 { session.near(frame) } else { None };
    }
    let Some((middle, reach)) = closer.near else {
        return whole;
    };
    // Pixels of the video along the shorter side, before it is enlarged.
    let room = f64::from(space.size().min_elem() / whole.scale);
    let shows = |times: &f32| 2.0 * GROWTH * reach * f64::from(*times) <= room;
    let times = TIMES.into_iter().find(shows);
    times.map_or(whole, |times| whole.enlarged(space, times, middle))
}
