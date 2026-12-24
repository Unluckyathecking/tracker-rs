//! Taking hold of the ends of a measuring tool on the video.

use super::ends::End;
use super::{Canvas, Grip};
use crate::model::Session;
use tracker_core::geom::Point;

/// A tool shorter than this on the screen has no room for a handle in its middle.
const ROOM: f32 = 80.0;

/// What became of a tool whose handles were on show.
pub struct Moved<T> {
    pub to: Option<T>,
    pub is_let_go: bool,
}

/// A handle for one end.
pub fn end(canvas: &Canvas<'_>, session: &Session, name: &str, end: &End) -> Moved<End> {
    let Grip { to, is_let_go, .. } = canvas.handle(name, end.at);
    let to = to.map(|to| End::fixed(session, to));
    Moved { to, is_let_go }
}

/// A handle for all of a tool, unless it is small. `line` is what the handle is in the
/// middle of.
pub fn whole(
    canvas: &Canvas<'_>,
    session: &Session,
    name: &str,
    line: [Point; 2],
    ends: &[&End],
) -> Moved<Vec<End>> {
    let long = canvas
        .to_screen(line[0])
        .distance(canvas.to_screen(line[1]));
    if long < ROOM {
        return Moved {
            to: None,
            is_let_go: false,
        };
    }
    let middle = (line[0] + line[1]) * 0.5;
    let Grip { to, is_let_go, .. } = canvas.handle(name, middle);
    let to = to.map(|to| {
        let by = to - middle;
        let moved = |end: &&End| End { at: end.at + by };
        ends.iter().map(moved).collect::<Vec<End>>()
    });
    // It keeps its shape at the edge of the picture.
    let to = to.filter(|ends| ends.iter().all(|end| end.is_inside(session)));
    Moved { to, is_let_go }
}
