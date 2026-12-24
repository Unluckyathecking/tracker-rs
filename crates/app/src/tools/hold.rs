//! Taking hold of the ends of a measuring tool on the video, and letting them stick.

use super::ends::{self, End};
use super::{Canvas, Grip};
use crate::model::Session;
use eframe::egui::Stroke;
use tracker_core::geom::Point;

/// How far a hand can miss the middle of an object by, in points on the screen.
const REACH: f32 = 6.0;

/// A tool shorter than this on the screen has no room for a handle in its middle.
const ROOM: f32 = 80.0;

#[derive(Default)]
pub struct Hold {
    /// The handle that has been moved and not let go of yet. Without a movement,
    /// nothing may stick.
    moving: Option<String>,
    /// [`REACH`] in pixels of the video, as it was drawn last.
    reach: f64,
}

/// What became of a tool whose handles were on show.
pub struct Moved<T> {
    pub to: Option<T>,
    pub is_let_go: bool,
}

impl<T> Moved<T> {
    fn not(is_let_go: bool) -> Self {
        let to = None;
        Self { to, is_let_go }
    }
}

impl Hold {
    /// Before anything is drawn, as the video may have another size now.
    pub fn look(&mut self, canvas: &Canvas<'_>) {
        self.reach = f64::from(REACH / canvas.scale().max(1e-3));
    }

    /// The ends for a new tool. See [`ends::put`].
    pub fn put(&self, session: &Session, places: &[(usize, Point)]) -> Vec<End> {
        ends::put(session, places, self.reach)
    }

    /// Show that a click here would stick.
    pub fn aim(&self, canvas: &Canvas<'_>, session: &Session) {
        if let (Some(frame), Some(at)) = (canvas.frame, canvas.aim)
            && let Some((held, middle)) = ends::under(session, frame, at, self.reach)
        {
            would_stick(canvas, &held.name, middle);
        }
    }

    /// A handle for one end. `others` are those of the same tool, as no two of them go
    /// on the same object.
    pub fn end(
        &mut self,
        canvas: &Canvas<'_>,
        session: &Session,
        name: &str,
        end: &End,
        others: &[&End],
    ) -> Moved<End> {
        let place = canvas.frame.map(|frame| (frame, end.place(session, frame)));
        let Some((frame, Ok(place))) = place else {
            return Moved::not(false);
        };
        let Grip { to, is_let_go } = canvas.handle(name, place.pixel);
        if to.is_some() {
            self.moving = Some(name.to_owned());
        }
        if self.moving.as_deref() != Some(name) {
            return Moved::not(is_let_go);
        }
        let now = End::fixed(session, to.unwrap_or(place.pixel));
        let under = ends::under(session, frame, now.at, self.reach)
            .filter(|(held, _)| !others.iter().any(|end| ends::sticks(end, &held.name)));
        // It sticks once it is let go of. Before that it could not be pulled off.
        if is_let_go {
            self.moving = None;
            let to = Some(match under {
                Some((held, middle)) => End {
                    at: middle,
                    on: Some(held),
                },
                None => now,
            });
            return Moved { to, is_let_go };
        }
        if let Some((held, middle)) = under {
            would_stick(canvas, &held.name, middle);
        }
        let to = to.map(|_| now);
        Moved { to, is_let_go }
    }

    /// A handle for all of a tool, unless it goes along with an object or is small.
    /// `line` is what the handle is in the middle of.
    pub fn whole(
        &self,
        canvas: &Canvas<'_>,
        session: &Session,
        name: &str,
        line: [Point; 2],
        ends: &[&End],
    ) -> Moved<Vec<End>> {
        let long = canvas
            .to_screen(line[0])
            .distance(canvas.to_screen(line[1]));
        if long < ROOM || ends.iter().any(|end| end.on.is_some()) {
            return Moved::not(false);
        }
        let middle = (line[0] + line[1]) * 0.5;
        let Grip { to, is_let_go } = canvas.handle(name, middle);
        let to = to.map(|to| {
            let by = to - middle;
            let moved = |end: &&End| End {
                at: end.at + by,
                on: None,
            };
            ends.iter().map(moved).collect::<Vec<End>>()
        });
        // It keeps its shape at the edge of the picture.
        let to = to.filter(|ends| ends.iter().all(|end| end.is_inside(session)));
        Moved { to, is_let_go }
    }
}

fn would_stick(canvas: &Canvas<'_>, name: &str, middle: Point) {
    let at = canvas.to_screen(middle);
    let ring = Stroke::new(2.0, canvas.colour());
    canvas.painter().circle_stroke(at, 12.0, ring);
    canvas.label(middle, &format!("Sticks to \"{name}\""));
}
