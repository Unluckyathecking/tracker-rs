//! What the tool saves: the lines and regions on the picture, and which colour to look at.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::geom::Point;
use tracker_core::light::{Channel, Encoding, Line, Region};

pub const KEY: &str = "brightness";

/// Of each kind. More would hide the picture.
const MOST: usize = 8;

/// Shorter than this, in pixels, a line is a slip and has nothing to read.
const SHORTEST: f64 = 2.0;

/// The least width and height of a region. Any smaller, an ellipse could lie between the
/// middles of the pixels and hold none.
const SMALLEST: f64 = 2.0;

/// How wide a new line is, in pixels. Averaging over a few takes away much of the noise.
const WIDTH: f64 = 5.0;

/// A line to read along. Brightness is averaged across its width.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strip {
    /// Kept when another is deleted, as it may be written down somewhere.
    pub number: u32,
    pub from: Point,
    pub to: Point,
    /// In pixels.
    pub width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Shape {
    Rectangle,
    /// The one that fills the box between the corners.
    Ellipse,
}

/// A region to follow through the clip, in the box between two opposite corners.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub number: u32,
    pub shape: Shape,
    pub a: Point,
    pub b: Point,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marks {
    pub colour: Channel,
    pub lines: Vec<Strip>,
    pub regions: Vec<Patch>,
}

/// Which line or region, by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Line(u32),
    Region(u32),
}

impl Item {
    pub fn name(self) -> String {
        match self {
            Self::Line(number) => format!("Line {number}"),
            Self::Region(number) => format!("Region {number}"),
        }
    }
}

impl Strip {
    pub fn item(&self) -> Item {
        Item::Line(self.number)
    }

    pub fn line(&self) -> Line {
        Line {
            from: self.from,
            to: self.to,
            width: self.width,
        }
    }
}

impl Patch {
    pub fn item(&self) -> Item {
        Item::Region(self.number)
    }

    pub fn region(&self) -> Region {
        let (a, b) = (self.a, self.b);
        match self.shape {
            Shape::Rectangle => Region::Rectangle { a, b },
            Shape::Ellipse => Region::Ellipse { a, b },
        }
    }

    fn is_large_enough(&self) -> bool {
        let size = self.b - self.a;
        size.x.abs() >= SMALLEST && size.y.abs() >= SMALLEST
    }
}

impl Marks {
    pub fn of(session: &Session) -> Result<Self, String> {
        let marks: Self = session.part(KEY)?;
        let (w, h) = size(session);
        let inside = |p: Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
        let widths = 1.0..=widest(session);
        let line =
            |line: &Strip| inside(line.from) && inside(line.to) && widths.contains(&line.width);
        let region = |r: &Patch| inside(r.a) && inside(r.b) && r.is_large_enough();
        let is_right = are_in_order(marks.lines.iter().map(|line| line.number))
            && are_in_order(marks.regions.iter().map(|region| region.number))
            && marks.lines.iter().all(line)
            && marks.regions.iter().all(region);
        is_right.then_some(marks).ok_or_else(|| {
            "The lines and regions in this project make no sense, so they are not shown.".into()
        })
    }

    pub fn items(&self) -> Vec<Item> {
        let lines = self.lines.iter().map(Strip::item);
        lines.chain(self.regions.iter().map(Patch::item)).collect()
    }

    /// Put another line on the picture. A slip is passed over.
    pub fn add_line(session: &mut Session, from: Point, to: Point) -> Result<Option<Item>, String> {
        let mut marks = Self::of(session)?;
        let (from, to) = (on_picture(session, from), on_picture(session, to));
        if from.distance(to) < SHORTEST {
            return Ok(None);
        }
        let number = next(marks.lines.iter().map(|line| line.number))
            .ok_or("There is no room for more lines. Delete one first.")?;
        let width = WIDTH.min(widest(session));
        marks.lines.push(Strip {
            number,
            from,
            to,
            width,
        });
        session.set_part(KEY, "line of brightness", &marks)?;
        Ok(Some(Item::Line(number)))
    }

    /// Put another region on the picture. A slip is passed over.
    pub fn add_region(
        session: &mut Session,
        shape: Shape,
        a: Point,
        b: Point,
    ) -> Result<Option<Item>, String> {
        let mut marks = Self::of(session)?;
        let mut region = Patch {
            number: 0,
            shape,
            a: on_picture(session, a),
            b: on_picture(session, b),
        };
        if !region.is_large_enough() {
            return Ok(None);
        }
        region.number = next(marks.regions.iter().map(|region| region.number))
            .ok_or("There is no room for more regions. Delete one first.")?;
        marks.regions.push(region);
        session.set_part(KEY, "region of brightness", &marks)?;
        Ok(Some(region.item()))
    }

    pub fn delete(session: &mut Session, item: Item) -> Result<(), String> {
        let mut marks = Self::of(session)?;
        marks.lines.retain(|line| line.item() != item);
        marks.regions.retain(|region| region.item() != item);
        let label = match item {
            Item::Line(_) => "deleting a line",
            Item::Region(_) => "deleting a region",
        };
        session.set_part(KEY, label, &marks)
    }

    /// While an end is dragged. Call [`Session::settle`] after it. An end that would leave
    /// nothing of the line stays where it is.
    pub fn move_line(session: &mut Session, moved: Strip) -> Result<(), String> {
        let (from, to) = (
            on_picture(session, moved.from),
            on_picture(session, moved.to),
        );
        if from.distance(to) < SHORTEST {
            return Ok(());
        }
        Self::change_line(session, "moving a line", Strip { from, to, ..moved })
    }

    /// While the width is dragged. Call [`Session::settle`] after it.
    pub fn widen(session: &mut Session, line: Strip, width: f64) -> Result<(), String> {
        let width = width.clamp(1.0, widest(session));
        Self::change_line(session, "width of a line", Strip { width, ..line })
    }

    fn change_line(
        session: &mut Session,
        label: &'static str,
        changed: Strip,
    ) -> Result<(), String> {
        let mut marks = Self::of(session)?;
        for line in &mut marks.lines {
            if line.number == changed.number {
                *line = changed;
            }
        }
        session.adjust_part(KEY, label, &marks)
    }

    /// While a corner is dragged. Call [`Session::settle`] after it.
    pub fn move_region(session: &mut Session, moved: Patch) -> Result<(), String> {
        let mut marks = Self::of(session)?;
        let moved = Patch {
            a: on_picture(session, moved.a),
            b: on_picture(session, moved.b),
            ..moved
        };
        if !moved.is_large_enough() {
            return Ok(());
        }
        for region in &mut marks.regions {
            if region.number == moved.number {
                *region = moved;
            }
        }
        session.adjust_part(KEY, "moving a region", &marks)
    }

    pub fn look_at(session: &mut Session, colour: Channel) -> Result<(), String> {
        let marks = Self::of(session)?;
        session.set_part(KEY, "colour of brightness", &Self { colour, ..marks })
    }
}

/// Numbers go up, from one, and there are not too many.
fn are_in_order(numbers: impl Iterator<Item = u32>) -> bool {
    let numbers: Vec<u32> = [0].into_iter().chain(numbers).collect();
    numbers.len() <= MOST + 1 && numbers.windows(2).all(|pair| pair[0] < pair[1])
}

fn next(numbers: impl Iterator<Item = u32>) -> Option<u32> {
    let numbers: Vec<u32> = numbers.collect();
    let last = numbers.last().copied().unwrap_or(0);
    last.checked_add(1).filter(|_| numbers.len() < MOST)
}

fn size(session: &Session) -> (f64, f64) {
    (session.clip.width as f64, session.clip.height as f64)
}

/// The most that a line's brightness can be averaged over, in pixels.
pub fn widest(session: &Session) -> f64 {
    let (w, h) = size(session);
    w.min(h).max(1.0)
}

/// A place at the very edge of the screen's picture can be a hair outside.
fn on_picture(session: &Session, at: Point) -> Point {
    let (w, h) = size(session);
    Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h))
}

/// How the colours of the clip are stored, as the window takes them for its picture too.
pub fn encoding(session: &Session) -> Encoding {
    Encoding::usual(session.clip.width, session.clip.height)
}

pub const COLOURS: [Channel; 4] = [
    Channel::Overall,
    Channel::Red,
    Channel::Green,
    Channel::Blue,
];

pub fn colour_name(colour: Channel) -> &'static str {
    match colour {
        Channel::Overall => "All colours",
        Channel::Red => "Red",
        Channel::Green => "Green",
        Channel::Blue => "Blue",
    }
}

/// As on the axis of a graph.
pub fn quantity(colour: Channel) -> &'static str {
    match colour {
        Channel::Overall => "Brightness",
        Channel::Red => "Brightness of red",
        Channel::Green => "Brightness of green",
        Channel::Blue => "Brightness of blue",
    }
}

/// Seconds on the clock of the graph and the table.
pub fn time(session: &Session, frame: usize) -> f64 {
    let project = session.project();
    (session.clip.time(frame) - project.zero().time) * project.time_scale()
}

/// What the numbers mean and what they do not.
pub const MEANING: &str = "Brightness is the number stored in the video, from 0 (black) to 255 \
    (white). It is not in proportion to the light: twice the light does not give twice the number.";

/// Whatever is compared between frames depends on this.
pub const EXPOSURE: &str = "A camera that adjusts its exposure by itself changes the brightness \
    of everything, so lock the exposure if you can.";
