//! From the picture stored to the one shown: turned upright, with square pixels.

use tracker_core::image::Yuv;
use tracker_core::video::{Ratio, VideoError, shown_size};

/// What a file says about showing its pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub stored: (usize, usize),
    /// Quarter turns clockwise.
    pub turns: u32,
    /// Left and right swapped, after turning.
    pub mirrored: bool,
    /// Size shown.
    pub shown: (usize, usize),
}

impl Shape {
    /// `pixel` is the width of a stored pixel over its height.
    pub fn new(
        stored: (usize, usize),
        pixel: Ratio,
        turns: u32,
        mirrored: bool,
    ) -> Result<Self, VideoError> {
        let sideways = !turns.is_multiple_of(2);
        let (width, height, pixel) = if sideways {
            let Ratio { top, bottom } = pixel;
            let turned = Ratio {
                top: bottom,
                bottom: top,
            };
            (stored.1, stored.0, turned)
        } else {
            (stored.0, stored.1, pixel)
        };
        Ok(Self {
            stored,
            turns: turns % 4,
            mirrored,
            shown: shown_size(width, height, Some(pixel))?,
        })
    }

    /// `None` if the picture is not of the size stored.
    pub fn show(&self, image: Yuv) -> Option<Yuv> {
        if (image.width, image.height) != self.stored {
            return None;
        }
        let mut image = image;
        if self.turns != 0 || self.mirrored {
            let upright = if self.turns.is_multiple_of(2) {
                self.stored
            } else {
                (self.stored.1, self.stored.0)
            };
            image = each_plane(&image, upright, |plane, w, h| self.turn(plane, w, h))?;
        }
        let (from, to) = (image.width, self.shown.0);
        if from == to {
            return Some(image);
        }
        each_plane(&image, self.shown, |plane, w, h| {
            let to = if w == from { to } else { to.div_ceil(2) };
            let places = between(w, to);
            let mut out = Vec::with_capacity(to * h);
            for row in plane.chunks_exact(w) {
                out.extend(places.iter().map(|place| place.read(row)));
            }
            out
        })
    }

    fn turn(&self, plane: &[u8], width: usize, height: usize) -> Vec<u8> {
        let (across, down) = if self.turns.is_multiple_of(2) {
            (width, height)
        } else {
            (height, width)
        };
        let (row, column) = (width as isize, 1);
        let mut out = Vec::with_capacity(plane.len());
        for y in 0..down {
            // Where this row begins in the plane, and the way to its next pixel.
            let (mut at, mut step) = match self.turns {
                0 => (y * width, column),
                1 => ((height - 1) * width + y, -row),
                2 => (plane.len() - 1 - y * width, -column),
                _ => (width - 1 - y, row),
            };
            if self.mirrored {
                at = at.wrapping_add_signed((across as isize - 1) * step);
                step = -step;
            }
            out.extend((0..across as isize).map(|x| plane[at.wrapping_add_signed(x * step)]));
        }
        out
    }
}

/// A picture of the size given, from a change made to each plane, its width and height.
fn each_plane(
    image: &Yuv,
    (width, height): (usize, usize),
    change: impl Fn(&[u8], usize, usize) -> Vec<u8>,
) -> Option<Yuv> {
    let mut planes = Vec::with_capacity(Yuv::byte_len(width, height));
    for plane in 0..3 {
        let (data, w, h) = image.plane(plane);
        planes.extend_from_slice(&change(data, w, h));
    }
    Yuv::new(width, height, planes)
}

/// A place between two samples of a row, or on one.
struct Place {
    before: usize,
    after: usize,
    /// How far towards the one after, in 65536ths.
    share: u32,
}

impl Place {
    fn read(&self, row: &[u8]) -> u8 {
        let (a, b) = (u32::from(row[self.before]), u32::from(row[self.after]));
        ((a * (65536 - self.share) + b * self.share + 32768) >> 16) as u8
    }
}

/// Where to read a row of one length to make a row of another.
fn between(from: usize, to: usize) -> Vec<Place> {
    let step = from as f64 / to as f64;
    let last = from - 1;
    let place = |x| {
        let at = ((x as f64 + 0.5) * step - 0.5).clamp(0.0, last as f64);
        let before = at as usize;
        Place {
            before,
            after: (before + 1).min(last),
            share: (at.fract() * 65536.0).round() as u32,
        }
    };
    (0..to).map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: Ratio = Ratio { top: 1, bottom: 1 };

    /// Four by two: brightness 1 to 8 in reading order, colours 11 12 and 21 22.
    fn picture() -> Yuv {
        Yuv::new(4, 2, vec![1, 2, 3, 4, 5, 6, 7, 8, 11, 12, 21, 22]).unwrap()
    }

    fn show(turns: u32, mirrored: bool) -> Yuv {
        let shape = Shape::new((4, 2), SQUARE, turns, mirrored).unwrap();
        let shown = shape.show(picture()).unwrap();
        assert_eq!((shown.width, shown.height), shape.shown);
        shown
    }

    #[test]
    fn pictures_are_turned_clockwise_then_mirrored() {
        assert_eq!(show(0, false), picture());
        let right = [5, 1, 6, 2, 7, 3, 8, 4, 11, 12, 21, 22];
        assert_eq!(show(1, false), Yuv::new(2, 4, right.to_vec()).unwrap());
        let over = [8, 7, 6, 5, 4, 3, 2, 1, 12, 11, 22, 21];
        assert_eq!(show(2, false), Yuv::new(4, 2, over.to_vec()).unwrap());
        let left = [4, 8, 3, 7, 2, 6, 1, 5, 12, 11, 22, 21];
        assert_eq!(show(3, false), Yuv::new(2, 4, left.to_vec()).unwrap());
        let mirrored = [4, 3, 2, 1, 8, 7, 6, 5, 12, 11, 22, 21];
        assert_eq!(show(0, true), Yuv::new(4, 2, mirrored.to_vec()).unwrap());
        let both = [1, 5, 2, 6, 3, 7, 4, 8, 11, 12, 21, 22];
        assert_eq!(show(1, true), Yuv::new(2, 4, both.to_vec()).unwrap());
    }

    #[test]
    fn wide_pixels_are_stretched_square() {
        let wide = Ratio { top: 3, bottom: 2 };
        let shape = Shape::new((4, 2), wide, 0, false).unwrap();
        let shown = shape.show(picture()).unwrap();
        assert_eq!((shown.width, shown.height), (6, 2));
        assert_eq!(shown.data[..6], [1, 2, 2, 3, 4, 4]);
        // On its side the same pixels are tall, so the picture gets narrower.
        let shape = Shape::new((40, 60), wide, 1, false).unwrap();
        assert_eq!(shape.shown, (40, 40));
    }

    #[test]
    fn a_picture_of_another_size_is_refused() {
        let shape = Shape::new((2, 4), SQUARE, 0, false).unwrap();
        assert_eq!(shape.show(picture()), None);
        assert!(Shape::new((0, 4), SQUARE, 0, false).is_err());
    }
}
