//! Turning a decoded picture into one for the screen.

use tracker_core::image::Yuv;

/// Longest side of a picture for the screen. Every graphics card takes this much,
/// and few screens show more.
pub const LONGEST: usize = 2048;

/// Pictures at least this many pixels both ways use the colours of HD video.
const HD: usize = 720;

/// A picture ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub width: usize,
    pub height: usize,
    /// Red, green, blue and an opaque alpha for each pixel.
    pub rgba: Vec<u8>,
    /// Width and height of the part of the video that it shows, in the video's own
    /// pixels. A few at the right and the bottom are left out if the size does not
    /// divide evenly.
    pub covers: (usize, usize),
}

/// How much of each colour a step in the picture's own values makes, in parts of
/// `ONE`.
struct Matrix {
    red_v: i32,
    green_u: i32,
    green_v: i32,
    blue_u: i32,
}

const ONE: i32 = 1 << 16;
/// Brightness runs from 16 to 235.
const BRIGHT: i32 = 76_309;

/// ITU-R BT.601, for smaller pictures.
const SD_MATRIX: Matrix = Matrix {
    red_v: 104_597,
    green_u: -25_675,
    green_v: -53_279,
    blue_u: 132_201,
};

/// ITU-R BT.709, for HD.
const HD_MATRIX: Matrix = Matrix {
    red_v: 117_489,
    green_u: -13_975,
    green_v: -34_925,
    blue_u: 138_438,
};

impl Matrix {
    fn rgba(&self, y: i32, u: i32, v: i32) -> [u8; 4] {
        let y = (y - 16) * BRIGHT + ONE / 2;
        let (u, v) = (u - 128, v - 128);
        let level = |sum: i32| (sum >> 16).clamp(0, 255) as u8;
        [
            level(y + self.red_v * v),
            level(y + self.green_u * u + self.green_v * v),
            level(y + self.blue_u * u),
            255,
        ]
    }
}

/// Make a picture for the screen, a whole number of times smaller if a side is longer
/// than `longest`. Each of its pixels is the mean of the square it stands for.
pub fn for_screen(image: &Yuv, longest: usize) -> Shown {
    let shrink = image.width.max(image.height).div_ceil(longest);
    let size = |all: usize| (all / shrink).max(1);
    let (width, height) = (size(image.width), size(image.height));
    let rgba = colours(image, (width, height), |column, row| {
        if shrink == 1 {
            pixel(image, column, row)
        } else {
            square(image, column * shrink, row * shrink, shrink)
        }
    });
    Shown {
        width,
        height,
        rgba,
        covers: (
            (width * shrink).min(image.width),
            (height * shrink).min(image.height),
        ),
    }
}

/// A part of a picture with every pixel it has, for a closer look. Its corner is at
/// `left`, `top`, and it ends where the picture does.
pub fn part(image: &Yuv, (left, top): (usize, usize), side: usize) -> Shown {
    let (left, top) = (left.min(image.width - 1), top.min(image.height - 1));
    let (width, height) = (side.min(image.width - left), side.min(image.height - top));
    let at = |column, row| pixel(image, left + column, top + row);
    Shown {
        width,
        height,
        rgba: colours(image, (width, height), at),
        covers: (width, height),
    }
}

/// Red, green, blue and alpha for each pixel, from its brightness and colour.
fn colours(
    image: &Yuv,
    (width, height): (usize, usize),
    at: impl Fn(usize, usize) -> (i32, i32, i32),
) -> Vec<u8> {
    let matrix = if image.width.min(image.height) >= HD {
        &HD_MATRIX
    } else {
        &SD_MATRIX
    };
    let mut rgba = Vec::with_capacity(4 * width * height);
    for row in 0..height {
        for column in 0..width {
            let (y, u, v) = at(column, row);
            rgba.extend_from_slice(&matrix.rgba(y, u, v));
        }
    }
    rgba
}

fn pixel(image: &Yuv, x: usize, y: usize) -> (i32, i32, i32) {
    let at = |plane: usize, x: usize, y: usize| {
        let (data, width, _) = image.plane(plane);
        i32::from(data[y * width + x])
    };
    (at(0, x, y), at(1, x / 2, y / 2), at(2, x / 2, y / 2))
}

/// Means over a square of the video whose corner is at `x`, `y`.
fn square(image: &Yuv, x: usize, y: usize, side: usize) -> (i32, i32, i32) {
    let colour = |plane| {
        let half = |at: usize| (at / 2, (at + side).div_ceil(2));
        mean(image, plane, half(x), half(y))
    };
    (
        mean(image, 0, (x, x + side), (y, y + side)),
        colour(1),
        colour(2),
    )
}

/// Mean of one plane between these columns and rows, as far as the plane goes.
fn mean(image: &Yuv, plane: usize, x: (usize, usize), y: (usize, usize)) -> i32 {
    let (data, width, height) = image.plane(plane);
    let (right, bottom) = (x.1.min(width), y.1.min(height));
    let sum: usize = (y.0..bottom)
        .flat_map(|row| &data[row * width + x.0..row * width + right])
        .map(|value| usize::from(*value))
        .sum();
    let count = (right - x.0) * (bottom - y.0);
    ((sum + count / 2) / count) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of one colour.
    fn plain(width: usize, height: usize, [y, u, v]: [u8; 3]) -> Yuv {
        let luma = width * height;
        let chroma = (Yuv::byte_len(width, height) - luma) / 2;
        let data = [vec![y; luma], vec![u; chroma], vec![v; chroma]].concat();
        Yuv::new(width, height, data).unwrap()
    }

    fn assert_colour(shown: &Shown, expected: [u8; 3]) {
        for pixel in shown.rgba.chunks(4) {
            for (got, want) in pixel.iter().zip(expected) {
                assert!(got.abs_diff(want) <= 2, "{pixel:?} is not {expected:?}");
            }
            assert_eq!(pixel[3], 255);
        }
    }

    /// The published values of full colour bars, for each standard.
    #[test]
    fn colour_bars_come_out_in_their_colours() {
        let bars = [
            ([255, 255, 255], [235, 128, 128], [235, 128, 128]),
            ([0, 0, 0], [16, 128, 128], [16, 128, 128]),
            ([255, 0, 0], [81, 90, 240], [63, 102, 240]),
            ([0, 255, 0], [145, 54, 34], [173, 42, 26]),
            ([0, 0, 255], [41, 240, 110], [32, 240, 118]),
        ];
        for (colour, small, hd) in bars {
            assert_colour(&for_screen(&plain(6, 4, small), LONGEST), colour);
            assert_colour(&for_screen(&plain(HD, HD, hd), LONGEST), colour);
        }
    }

    #[test]
    fn an_ordinary_picture_keeps_every_pixel_in_its_place() {
        let mut image = plain(5, 3, [16, 128, 128]);
        image.data[5 + 3] = 235;
        let shown = for_screen(&image, LONGEST);
        assert_eq!((shown.width, shown.height, shown.covers), (5, 3, (5, 3)));
        let white: Vec<usize> = (0..15).filter(|i| shown.rgba[4 * i] > 128).collect();
        assert_eq!(white, [5 + 3]);
    }

    #[test]
    fn a_huge_picture_says_which_part_of_the_video_it_shows() {
        // Three times too large, and neither side divides by three.
        let (width, height) = (3 * LONGEST - 2, 8);
        let mut image = plain(width, height, [16, 128, 128]);
        for row in 3..6 {
            image.data[row * width + 300..row * width + 303].fill(235);
        }
        let shown = for_screen(&image, LONGEST);
        assert_eq!((shown.width, shown.height), (LONGEST - 1, 2));
        assert_eq!(shown.covers, (3 * (LONGEST - 1), 6));
        let white: Vec<usize> = (0..2 * shown.width)
            .filter(|i| shown.rgba[4 * i] == 255)
            .collect();
        assert_eq!(white, [shown.width + 100]);
    }

    /// What a person would click on, in the video's pixels.
    #[test]
    fn a_small_ball_does_not_move_in_a_smaller_picture() {
        let (width, height, ball, radius) = (1920, 1080, (701.0, 503.0), 6.0);
        let mut image = plain(width, height, [16, 128, 128]);
        for (i, value) in image.data[..width * height].iter_mut().enumerate() {
            let (x, y) = ((i % width) as f64 + 0.5, (i / width) as f64 + 0.5);
            if f64::hypot(x - ball.0, y - ball.1) < radius {
                *value = 235;
            }
        }
        for longest in [LONGEST, 960, 640] {
            let shown = for_screen(&image, longest);
            let shrink = shown.covers.0 as f64 / shown.width as f64;
            let (mut sum, mut x, mut y) = (0.0, 0.0, 0.0);
            for (i, pixel) in shown.rgba.chunks(4).enumerate() {
                let light = f64::from(pixel[0]);
                sum += light;
                x += light * ((i % shown.width) as f64 + 0.5) * shrink;
                y += light * ((i / shown.width) as f64 + 0.5) * shrink;
            }
            let off = f64::hypot(x / sum - ball.0, y / sum - ball.1);
            assert!(off < 0.05, "{off} at {longest}");
        }
    }

    #[test]
    fn a_part_has_every_pixel_of_the_video() {
        let mut image = plain(HD + 1, HD + 1, [16, 128, 128]);
        image.data[700 * (HD + 1) + 715] = 235;
        let whole = for_screen(&image, LONGEST);
        let near = part(&image, (712, 699), 40);
        assert_eq!((near.width, near.height), (9, 22));
        for row in 0..near.height {
            let from = 4 * ((699 + row) * whole.width + 712);
            let here = 4 * row * near.width..4 * (row + 1) * near.width;
            assert_eq!(near.rgba[here], whole.rgba[from..from + 4 * near.width]);
        }
        assert_eq!(near.rgba[4 * (near.width + 3)], 255);
    }

    #[test]
    fn a_shrunk_picture_keeps_its_colour() {
        let shown = for_screen(&plain(2 * LONGEST + 1, 5, [81, 90, 240]), LONGEST);
        assert_colour(&shown, [255, 0, 0]);
    }

    #[test]
    fn a_sliver_can_be_shown() {
        let shown = for_screen(&plain(2 * LONGEST, 1, [235, 128, 128]), LONGEST);
        assert_eq!((shown.width, shown.height), (LONGEST, 1));
        assert_eq!(shown.covers, (2 * LONGEST, 1));
        assert_colour(&shown, [255, 255, 255]);
    }
}
