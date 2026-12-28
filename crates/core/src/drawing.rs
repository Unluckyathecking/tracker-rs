//! Lines, arrows, shapes and words that a person puts on a video to explain it.
//!
//! They are only drawings, and nothing is measured from them. The window and a saved video
//! draw them from what is here, so that both show the same in the same places.

use crate::geom::Point;
use serde::{Deserialize, Serialize};

/// The most letters that the words of one drawing can have.
pub const LONGEST: usize = 60;

/// The sizes below are in units, of which the shorter side of the picture has this many.
pub const UNITS: f64 = 480.0;
/// How wide a line is, without its dark edge.
pub const WIDTH: f64 = 3.0;
/// The dark edge at each side of a line, and how strong it is, out of 255.
pub const EDGE: f64 = 1.0;
pub const EDGE_STRENGTH: u8 = 170;
/// The height of letters, as fonts count it.
pub const LETTERS: f64 = 16.0;
/// How strong the dark plate under words is, out of 255.
pub const PLATE_STRENGTH: u8 = 190;
/// Pixels for each unit, on a picture of this size.
pub fn unit(picture: Point) -> f64 {
    picture.x.min(picture.y) / UNITS
}

const HEAD: f64 = 18.0;
/// The plate reaches further on the side where it can be taken hold of.
const PLATE: Point = Point::new(12.0, 24.0);
const PLATE_END: f64 = 6.0;
const MARGIN: f64 = 2.0;

/// All are light, and all lines have dark edges. So one of the two shows on any picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colour {
    #[default]
    Yellow,
    White,
    Orange,
    Blue,
    Green,
    Pink,
}

impl Colour {
    pub const ALL: [Self; 6] = [
        Self::Yellow,
        Self::White,
        Self::Orange,
        Self::Blue,
        Self::Green,
        Self::Pink,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Yellow => "Yellow",
            Self::White => "White",
            Self::Orange => "Orange",
            Self::Blue => "Blue",
            Self::Green => "Green",
            Self::Pink => "Pink",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Yellow => [0xFF, 0xE1, 0x4D],
            Self::White => [0xFF, 0xFF, 0xFF],
            Self::Orange => [0xFF, 0x9A, 0x3D],
            Self::Blue => [0x7C, 0xCB, 0xFF],
            Self::Green => [0x7F, 0xE3, 0x6B],
            Self::Pink => [0xFF, 0x9B, 0xD2],
        }
    }
}

/// What is drawn, in pixels of the video.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Figure {
    Line {
        ends: [Point; 2],
    },
    /// It points to the second end.
    Arrow {
        ends: [Point; 2],
    },
    /// As large as fits between two opposite corners.
    Ellipse {
        corners: [Point; 2],
    },
    Rectangle {
        corners: [Point; 2],
    },
    /// The words begin at this place, and stand half above it and half below.
    Text {
        at: Point,
        words: String,
    },
}

/// The frames that show a drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum When {
    #[default]
    WholeClip,
    /// From one to the other, with both. They can be the same.
    Frames { first: usize, last: usize },
}

impl When {
    pub fn has(self, frame: usize) -> bool {
        match self {
            Self::WholeClip => true,
            Self::Frames { first, last } => (first..=last).contains(&frame),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    /// Kept when another is deleted.
    pub number: u32,
    pub figure: Figure,
    pub colour: Colour,
    pub when: When,
}

impl Figure {
    /// The places that it goes by.
    pub fn places(&self) -> &[Point] {
        match self {
            Self::Line { ends } | Self::Arrow { ends } => ends,
            Self::Ellipse { corners } | Self::Rectangle { corners } => corners,
            Self::Text { at, .. } => std::slice::from_ref(at),
        }
    }

    pub fn places_mut(&mut self) -> &mut [Point] {
        match self {
            Self::Line { ends } | Self::Arrow { ends } => ends,
            Self::Ellipse { corners } | Self::Rectangle { corners } => corners,
            Self::Text { at, .. } => std::slice::from_mut(at),
        }
    }

    pub fn words(&self) -> Option<&str> {
        match self {
            Self::Text { words, .. } => Some(words),
            _ => None,
        }
    }

    /// The lines to draw on a picture, each through its points, and none for words. `placed`
    /// says where a place of the video is on it, and `unit` how large a unit is there.
    pub fn lines(&self, placed: impl Fn(Point) -> Point, unit: f64) -> Vec<Vec<Point>> {
        /// Enough to look round when it is enlarged.
        const CORNERS: usize = 144;
        match self {
            Self::Line { ends } => vec![ends.map(placed).to_vec()],
            Self::Arrow { ends } => {
                let [from, tip] = ends.map(placed);
                let length = from.distance(tip);
                if length < 1e-6 {
                    return vec![vec![from, tip]];
                }
                let back = (from - tip) * (1.0 / length);
                // A short arrow has a smaller head, or it would be nothing but head.
                let head = (HEAD * unit).min(0.6 * length);
                let barb = |turn: f64| tip + back.rotated(turn) * head;
                vec![vec![from, tip], vec![barb(0.5), tip, barb(-0.5)]]
            }
            Self::Ellipse { corners: [a, b] } => {
                let (middle, half) = ((*a + *b) * 0.5, (*b - *a) * 0.5);
                let corner = |n: usize| {
                    let angle = std::f64::consts::TAU * (n % CORNERS) as f64 / CORNERS as f64;
                    let (sin, cos) = angle.sin_cos();
                    placed(middle + Point::new(half.x * cos, half.y * sin))
                };
                vec![(0..=CORNERS).map(corner).collect()]
            }
            Self::Rectangle { corners: [a, b] } => {
                let (c, d) = (Point::new(b.x, a.y), Point::new(a.x, b.y));
                vec![[*a, c, *b, d, *a].map(placed).to_vec()]
            }
            Self::Text { .. } => Vec::new(),
        }
    }
}

impl Drawing {
    /// Whether it can be on a video of this size, with this last frame. It may come from a
    /// file that anybody has changed.
    pub fn is_sound(&self, (width, height): (f64, f64), last_frame: usize) -> bool {
        let inside = |p: &Point| (0.0..=width).contains(&p.x) && (0.0..=height).contains(&p.y);
        let has_frames = match self.when {
            When::WholeClip => true,
            When::Frames { first, last } => first <= last && last <= last_frame,
        };
        let is_right = |words: &str| tidy(words) == words && !words.is_empty();
        has_frames
            && self.figure.places().iter().all(inside)
            && self.figure.words().is_none_or(is_right)
    }
}

/// Words on one line, and no more of them than there is room for.
pub fn tidy(words: &str) -> String {
    let plain = |c: char| if c.is_control() { ' ' } else { c };
    let words: String = words.trim().chars().map(plain).take(LONGEST).collect();
    words.trim().into()
}

/// The dark plate that words stand on, in pixels of the picture that it is drawn on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    /// The one at the top left.
    pub corner: Point,
    pub size: Point,
    /// Where the words begin, half way down.
    pub words: Point,
}

impl Plate {
    /// For words this wide at a place of a picture, moved if it would leave that.
    pub fn new(at: Point, width: f64, unit: f64, picture: Point) -> Self {
        let size = Point::new(PLATE.x + PLATE_END, PLATE.y) * unit + Point::new(width, 0.0);
        let gap = MARGIN * unit;
        // If there is no room at all the start matters most.
        let within = |at: f64, size: f64, all: f64| at.min(all - gap - size).max(gap);
        let corner = Point::new(
            within(at.x, size.x, picture.x),
            within(at.y - 0.5 * size.y, size.y, picture.y),
        );
        Self {
            corner,
            size,
            words: corner + Point::new(PLATE.x, 0.5 * PLATE.y) * unit,
        }
    }

    /// Where it can be taken hold of, which is the place that the words go by.
    pub fn hold(&self) -> Point {
        self.corner + Point::new(0.0, 0.5 * self.size.y)
    }
}

/// The unit that makes words small enough for a picture, if they are this wide with `unit`.
pub fn unit_that_fits(width: f64, unit: f64, picture_width: f64) -> f64 {
    let needed = width + (PLATE.x + PLATE_END + 2.0 * MARGIN) * unit;
    unit * (picture_width / needed).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrow(from: (f64, f64), to: (f64, f64)) -> Figure {
        Figure::Arrow {
            ends: [from, to].map(|(x, y)| Point::new(x, y)),
        }
    }

    fn drawing(figure: Figure, when: When) -> Drawing {
        Drawing {
            number: 1,
            figure,
            colour: Colour::Yellow,
            when,
        }
    }

    fn text(words: &str) -> Figure {
        Figure::Text {
            at: Point::new(1.0, 1.0),
            words: words.into(),
        }
    }

    /// The relative luminance of WCAG 2.
    fn light(rgb: [f64; 3]) -> f64 {
        let part = |c: f64| match c / 255.0 {
            c if c <= 0.04045 => c / 12.92,
            c => ((c + 0.055) / 1.055).powf(2.4),
        };
        0.2126 * part(rgb[0]) + 0.7152 * part(rgb[1]) + 0.0722 * part(rgb[2])
    }

    fn contrast(a: f64, b: f64) -> f64 {
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_colour_shows_on_any_grey() {
        for colour in Colour::ALL {
            let ink = light(colour.rgb().map(f64::from));
            for grey in 0..=255 {
                for strength in [EDGE_STRENGTH, PLATE_STRENGTH] {
                    let through = 1.0 - f64::from(strength) / 255.0;
                    let edge = light([f64::from(grey) * through; 3]);
                    let found = contrast(ink, edge);
                    assert!(found > 3.0, "{colour:?} on {grey}: {found}");
                }
                let paper = light([f64::from(grey); 3]);
                let edge = light([f64::from(grey) * (1.0 - f64::from(EDGE_STRENGTH) / 255.0); 3]);
                let shows = contrast(ink, paper).max(contrast(edge, paper));
                assert!(shows > 2.0, "{colour:?} on {grey}: {shows}");
            }
        }
    }

    #[test]
    fn an_arrow_points_to_its_second_end() {
        let same = |p: Point| p;
        let lines = arrow((0.0, 0.0), (100.0, 0.0)).lines(same, 1.0);
        assert_eq!(lines[0], [Point::new(0.0, 0.0), Point::new(100.0, 0.0)]);
        let [a, tip, b] = lines[1][..] else {
            panic!("a head has three points")
        };
        assert_eq!(tip, Point::new(100.0, 0.0));
        for barb in [a, b] {
            assert!((barb.distance(tip) - HEAD).abs() < 1e-9 && barb.x < 90.0);
        }
        assert!((a.y + b.y).abs() < 1e-9 && a.y.abs() > 5.0);
        // One without a length has no direction, and must not come to nonsense.
        let none = arrow((5.0, 5.0), (5.0, 5.0)).lines(same, 1.0);
        assert!(none.iter().flatten().all(|p| p.is_finite()));
    }

    #[test]
    fn an_ellipse_touches_its_box_and_closes() {
        let corners = [Point::new(10.0, 20.0), Point::new(110.0, 60.0)];
        let twice = |p: Point| p * 2.0;
        let lines = Figure::Ellipse { corners }.lines(twice, 1.0);
        let [round] = &lines[..] else {
            panic!("it is one line")
        };
        assert_eq!(round.first(), round.last());
        for p in round {
            let (x, y) = ((p.x / 2.0 - 60.0) / 50.0, (p.y / 2.0 - 40.0) / 20.0);
            assert!((x * x + y * y - 1.0).abs() < 1e-9);
        }
        let box_of = Figure::Rectangle { corners }.lines(twice, 1.0);
        assert_eq!((box_of[0].len(), box_of[0][0]), (5, box_of[0][4]));
    }

    #[test]
    fn frames_count_from_the_first_to_the_last() {
        let when = When::Frames { first: 3, last: 5 };
        let seen: Vec<usize> = (0..9).filter(|frame| when.has(*frame)).collect();
        assert_eq!(seen, [3, 4, 5]);
        assert!(When::WholeClip.has(0) && When::WholeClip.has(usize::MAX));
    }

    #[test]
    fn what_a_file_says_has_to_make_sense() {
        let sound = |figure, when| drawing(figure, when).is_sound((640.0, 480.0), 9);
        let good = arrow((0.0, 0.0), (640.0, 480.0));
        let frames = |first, last| When::Frames { first, last };
        assert!(sound(good.clone(), When::WholeClip) && sound(good.clone(), frames(9, 9)));
        for when in [frames(5, 4), frames(5, 10), frames(0, usize::MAX)] {
            assert!(!sound(good.clone(), when), "{when:?}");
        }
        for to in [
            (641.0, 1.0),
            (1.0, -1.0),
            (f64::NAN, 1.0),
            (1.0, f64::INFINITY),
        ] {
            assert!(!sound(arrow((1.0, 1.0), to), When::WholeClip), "{to:?}");
        }
        assert!(sound(text("ramp, 20°"), When::WholeClip));
        assert!(sound(text(&"é".repeat(LONGEST)), When::WholeClip));
        let long = "é".repeat(LONGEST + 1);
        for words in ["", " ", "two\nlines", " ramp", long.as_str()] {
            assert!(!sound(text(words), When::WholeClip), "{words:?}");
            let tidied = tidy(words);
            assert!(tidied.is_empty() || sound(text(&tidied), When::WholeClip));
        }
    }

    #[test]
    fn what_a_newer_version_adds_is_not_read_as_if_it_were_not_there() {
        let drawing = drawing(arrow((1.0, 2.0), (3.0, 4.0)), When::WholeClip);
        let good = serde_json::to_string(&drawing).unwrap();
        assert_eq!(serde_json::from_str::<Drawing>(&good).unwrap(), drawing);
        for (old, new) in [
            ("\"number\"", "\"width\":2,\"number\""),
            ("\"ends\"", "\"heads\":2,\"ends\""),
            ("arrow", "spiral"),
            ("yellow", "gold"),
            ("whole_clip", "sometimes"),
        ] {
            let newer = good.replacen(old, new, 1);
            assert_ne!(newer, good);
            assert!(serde_json::from_str::<Drawing>(&newer).is_err(), "{newer}");
        }
    }

    #[test]
    fn words_stay_in_the_picture() {
        let picture = Point::new(200.0, 100.0);
        for at in [(0.0, 0.0), (200.0, 100.0), (50.0, 50.0)] {
            let plate = Plate::new(Point::new(at.0, at.1), 80.0, 1.0, picture);
            let end = plate.corner + plate.size;
            assert!(plate.corner.x >= 0.0 && plate.corner.y >= 0.0, "{plate:?}");
            assert!(end.x <= 200.0 && end.y <= 100.0, "{plate:?}");
        }
        let plate = Plate::new(Point::new(50.0, 50.0), 80.0, 1.0, picture);
        assert_eq!(plate.hold(), Point::new(50.0, 50.0));
        let unit = unit_that_fits(1000.0, 1.0, 200.0);
        assert!(
            Plate::new(Point::default(), 1000.0 * unit, unit, picture)
                .size
                .x
                <= 200.0
        );
        assert_eq!(unit_that_fits(50.0, 1.5, 200.0), 1.5);
    }
}
