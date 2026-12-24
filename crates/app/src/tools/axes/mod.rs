//! The axes: typing where zero is and how they are turned, or turning them by a line
//! in the picture.

mod field;
mod panel;

use super::{Canvas, Plugin, Touch};
use crate::model::{Session, axes};
use eframe::egui::Ui;
use field::Field;
use tracker_core::geom::Point;

/// A shorter line, in pixels, is a slip.
const SHORTEST: f64 = 1.0;

/// The line that the axes can be turned by.
#[derive(Clone, Copy, Default, PartialEq)]
enum Line {
    #[default]
    None,
    /// It is being drawn, and this is its first end if that has been clicked.
    Drawing(Option<Point>),
    Drawn(Point, Point),
}

/// The part of the panel that a change was made with.
#[derive(Clone, Copy, PartialEq)]
enum About {
    Line,
    Angle,
    Zero,
    Look,
}

/// What came of the last change, for as long as nothing else has changed.
struct Said {
    about: About,
    text: String,
    is_problem: bool,
    /// Whether it has not been on show yet.
    is_new: bool,
    revision: u64,
}

/// What the panel says that depends on the axes.
#[derive(Default)]
struct Words {
    said: Option<Said>,
    /// That the line of known length is almost along an axis.
    known: Option<String>,
    directions: String,
    zero: &'static str,
}

#[derive(Default)]
pub struct Axes {
    line: Line,
    /// The line while it is dragged out.
    draft: Option<(Point, Point)>,
    /// Not on show yet.
    said: Option<Said>,
    words: Words,
    angle: Field,
    /// Where zero is, from the left edge and from the top edge.
    place: [Field; 2],
    /// From one line of the grid to the next, as it was last drawn.
    square: Option<String>,
    /// How far to move zero along x and along y.
    by: [String; 2],
}

impl Axes {
    /// Take in how a change went, with what to say if it was made.
    fn say(&mut self, session: &Session, about: About, done: Result<String, String>) {
        let is_problem = done.is_err();
        let text = done.unwrap_or_else(|why| why);
        self.said = Some(Said {
            about,
            text,
            is_problem,
            is_new: true,
            revision: session.revision(),
        });
    }

    fn finish(&mut self, from: Point, to: Point) {
        self.draft = None;
        self.line = if from.distance(to) < SHORTEST {
            Line::Drawing(None)
        } else {
            Line::Drawn(from, to)
        };
    }
}

impl Plugin for Axes {
    fn key(&self) -> &'static str {
        axes::KEY
    }

    fn name(&self) -> &'static str {
        "Axes"
    }

    fn about(&self) -> &'static str {
        "Choose where zero is and which way x and y point."
    }

    fn search(&self) -> &'static str {
        "origin coordinates angle tilt turn rotate level upright vertical horizontal slope \
         ramp incline direction positive hide show grid squares"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session.part::<axes::Look>(axes::KEY).err()
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, session: &Session) -> String {
        match self.line {
            Line::None if session.axes_look().hidden => "The axes are hidden.",
            Line::None => "Drag zero or the end of the x arrow, or type where they go.",
            Line::Drawing(None) => {
                "Drag along something level, upright or sloping, or click each end."
            }
            Line::Drawing(Some(_)) => "Click the other end.",
            Line::Drawn(..) => "Say what the line is. Its ends can still be moved.",
        }
        .into()
    }

    fn takes_touches(&self) -> bool {
        matches!(self.line, Line::Drawing(_))
    }

    fn touch(&mut self, _session: &mut Session, touch: Touch) {
        match touch {
            Touch::Click { at, .. } => match self.line {
                Line::Drawing(Some(from)) => self.finish(from, at),
                _ => self.line = Line::Drawing(Some(at)),
            },
            Touch::Drag { from, to, .. } => {
                self.line = Line::Drawing(None);
                self.draft = Some((from, to));
            }
            Touch::Drop { from, to, .. } => self.finish(from, to),
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        if session.in_hand() != Some(axes::KEY) {
            return;
        }
        self.square = canvas.grid_step(session);
        // A slope often starts at zero, where a handle would take the click.
        canvas.axes(session, canvas.is_active && self.line == Line::None);
        if let Line::Drawn(from, to) = &mut self.line {
            canvas.line(*from, *to);
            for (end, name) in [
                (from, "Drawn line, first end"),
                (to, "Drawn line, last end"),
            ] {
                *end = canvas.handle(name, *end).to.unwrap_or(*end);
            }
        }
        let first = match self.line {
            Line::Drawing(first) => first,
            _ => None,
        };
        if let Some((from, to)) = self.draft.or(first.zip(canvas.aim)) {
            canvas.line(from, to);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.show(ui, session);
    }
}
