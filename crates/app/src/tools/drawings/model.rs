//! What the tool saves, and how it changes that.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::drawing::{Colour, Drawing, Figure, When, tidy};
use tracker_core::geom::Point;

pub const KEY: &str = "drawings";

/// More would hide the picture.
const MOST: usize = 50;
const FULL: &str = "There is no room for more drawings. Delete one first.";

/// Two places nearer to each other than this, in pixels, are a slip.
const SHORTEST: f64 = 1.0;

/// What can be drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Line,
    #[default]
    Arrow,
    Ellipse,
    Rectangle,
    Text,
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Line,
        Self::Arrow,
        Self::Ellipse,
        Self::Rectangle,
        Self::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Arrow => "Arrow",
            Self::Ellipse => "Ellipse",
            Self::Rectangle => "Rectangle",
            Self::Text => "Text",
        }
    }

    fn of(figure: &Figure) -> Self {
        match figure {
            Figure::Line { .. } => Self::Line,
            Figure::Arrow { .. } => Self::Arrow,
            Figure::Ellipse { .. } => Self::Ellipse,
            Figure::Rectangle { .. } => Self::Rectangle,
            Figure::Text { .. } => Self::Text,
        }
    }

    /// One between two places. Words have only one, and are typed.
    pub fn between(self, from: Point, to: Point) -> Option<Figure> {
        let both = [from, to];
        match self {
            Self::Line => Some(Figure::Line { ends: both }),
            Self::Arrow => Some(Figure::Arrow { ends: both }),
            Self::Ellipse => Some(Figure::Ellipse { corners: both }),
            Self::Rectangle => Some(Figure::Rectangle { corners: both }),
            Self::Text => None,
        }
    }
}

pub fn name(drawing: &Drawing) -> String {
    format!("{} {}", Kind::of(&drawing.figure).name(), drawing.number)
}

/// The frames that show it, in words.
pub fn frames(when: When) -> String {
    match when {
        When::WholeClip => "the whole clip".into(),
        When::Frames { first, last } if first == last => format!("only frame {first}"),
        When::Frames { first, last } => format!("frames {first} to {last}"),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawings {
    /// The last one is on top.
    pub all: Vec<Drawing>,
}

fn size(session: &Session) -> (f64, f64) {
    (session.clip.width as f64, session.clip.height as f64)
}

impl Drawings {
    pub fn of(session: &Session) -> Result<Self, String> {
        let drawings: Self = session.part(KEY)?;
        let (size, last) = (size(session), session.clip.last());
        let mut before = 0;
        let mut is_right = |drawing: &Drawing| {
            let is_next = drawing.number > std::mem::replace(&mut before, drawing.number);
            is_next && drawing.is_sound(size, last)
        };
        if drawings.all.len() <= MOST && drawings.all.iter().all(&mut is_right) {
            Ok(drawings)
        } else {
            Err("The drawings in this project make no sense, so they are not shown.".into())
        }
    }

    pub fn get(&self, number: u32) -> Option<&Drawing> {
        self.all.iter().find(|drawing| drawing.number == number)
    }

    fn push(&mut self, figure: Figure, colour: Colour) -> Result<u32, String> {
        let last = self.all.last().map_or(0, |drawing| drawing.number);
        let number = last.checked_add(1).filter(|_| self.all.len() < MOST);
        let number = number.ok_or(FULL)?;
        self.all.push(Drawing {
            number,
            figure,
            colour,
            when: When::WholeClip,
        });
        Ok(number)
    }

    /// Put another one on the clip, and give its number.
    pub fn add(session: &mut Session, figure: Figure, colour: Colour) -> Result<u32, String> {
        let mut drawings = Self::of(session)?;
        let number = drawings.push(on_picture(session, figure), colour)?;
        session.set_part(KEY, "drawing", &drawings)?;
        Ok(number)
    }

    /// Why there can be no other one.
    pub fn is_full(session: &Session) -> Option<&'static str> {
        let drawings = Self::of(session).ok()?;
        (drawings.all.len() >= MOST).then_some(FULL)
    }

    /// Words while they are typed, so that whatever is saved has them. Gives the number of
    /// their drawing, or none as long as there are none. Call [`Session::settle`] after it.
    pub fn type_new(
        session: &mut Session,
        number: Option<u32>,
        (at, colour): (Point, Colour),
        typed: &str,
    ) -> Result<Option<u32>, String> {
        let words = tidy(typed);
        let mut drawings = Self::of(session)?;
        drawings
            .all
            .retain(|drawing| Some(drawing.number) != number);
        let number = if words.is_empty() {
            None
        } else {
            let figure = on_picture(session, Figure::Text { at, words });
            Some(drawings.push(figure, colour)?)
        };
        session.adjust_part(KEY, "drawing", &drawings)?;
        Ok(number)
    }

    /// Other words while they are typed. No words at all leave those from `before`.
    pub fn type_words(
        session: &mut Session,
        number: u32,
        typed: &str,
        before: &str,
    ) -> Result<(), String> {
        let typed = tidy(typed);
        let typed = if typed.is_empty() {
            before.into()
        } else {
            typed
        };
        let drawings = Self::with(session, number, |drawing| {
            if let Figure::Text { words, .. } = &mut drawing.figure {
                *words = typed;
            }
        })?;
        session.adjust_part(KEY, "the words of a drawing", &drawings)
    }

    pub fn delete(session: &mut Session, number: u32) -> Result<(), String> {
        let mut drawings = Self::of(session)?;
        drawings.all.retain(|drawing| drawing.number != number);
        session.set_part(KEY, "deleting a drawing", &drawings)
    }

    fn with(
        session: &Session,
        number: u32,
        change: impl FnOnce(&mut Drawing),
    ) -> Result<Self, String> {
        let mut drawings = Self::of(session)?;
        if let Some(drawing) = drawings.all.iter_mut().find(|d| d.number == number) {
            change(drawing);
        }
        Ok(drawings)
    }

    /// While it is dragged. Call [`Session::settle`] after it.
    pub fn move_to(session: &mut Session, number: u32, figure: Figure) -> Result<(), String> {
        let figure = on_picture(session, figure);
        let drawings = Self::with(session, number, |drawing| drawing.figure = figure)?;
        session.adjust_part(KEY, "moving a drawing", &drawings)
    }

    pub fn set_colour(session: &mut Session, number: u32, colour: Colour) -> Result<(), String> {
        let drawings = Self::with(session, number, |drawing| drawing.colour = colour)?;
        session.set_part(KEY, "the colour of a drawing", &drawings)
    }

    /// Call [`Session::settle`] after it, as the frames may still be typed.
    pub fn set_when(session: &mut Session, number: u32, when: When) -> Result<(), String> {
        let drawings = Self::with(session, number, |drawing| drawing.when = when)?;
        session.adjust_part(KEY, "the frames of a drawing", &drawings)
    }
}

/// A place at the very edge of the screen's picture can be a hair outside.
fn on_picture(session: &Session, mut figure: Figure) -> Figure {
    let (width, height) = size(session);
    for at in figure.places_mut() {
        *at = Point::new(at.x.clamp(0.0, width), at.y.clamp(0.0, height));
    }
    figure
}

/// Whether two places are far enough apart to draw something between them.
pub fn are_apart(from: Point, to: Point) -> bool {
    from.distance(to) >= SHORTEST
}

/// All of it moved by as much of this as the picture has room for.
pub fn moved(session: &Session, figure: &Figure, by: Point) -> Figure {
    let (width, height) = size(session);
    let mut figure = figure.clone();
    let room = |by: f64, all: f64, along: fn(&Point) -> f64| {
        let places = || figure.places().iter().map(along);
        let least = places().fold(all, f64::min);
        let most = places().fold(0.0, f64::max);
        by.max(-least).min(all - most)
    };
    let by = Point::new(room(by.x, width, |p| p.x), room(by.y, height, |p| p.y));
    for at in figure.places_mut() {
        *at = *at + by;
    }
    figure
}

/// Frames to begin with when a drawing is to be shown from one to another. They are two, or
/// it would be the same as only one.
pub fn some_frames(session: &Session) -> When {
    let (now, end) = (session.frame(), session.used_part().1);
    if now < end {
        When::Frames {
            first: now,
            last: end,
        }
    } else {
        When::Frames {
            first: now.saturating_sub(1),
            last: now,
        }
    }
}

/// One frame typed in a box, if the clip has it.
pub fn typed_frame(session: &Session, text: &str) -> Option<usize> {
    let frame = text.trim().parse::<usize>().ok();
    frame.filter(|frame| *frame <= session.clip.last())
}

/// The frames typed in two boxes.
pub fn typed_frames(session: &Session, [first, last]: &[String; 2]) -> Result<When, String> {
    let end = session.clip.last();
    let read = |text: &str| {
        typed_frame(session, text).ok_or_else(|| format!("Type whole numbers from 0 to {end}."))
    };
    let (first, last) = (read(first)?, read(last)?);
    if first > last {
        return Err("The first frame has to come before the last one.".into());
    }
    Ok(When::Frames { first, last })
}
