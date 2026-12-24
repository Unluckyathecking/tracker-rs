//! Undo a bent lens and a tilt, and say how certain that is.

use super::fit::{BULGE, Fitted, Numbers, TILT, seen};
use crate::calibration::{Lens, apply};
use crate::geom::Point;
use nalgebra::{Matrix3, Matrix6};

/// Three degrees, as a slope.
const TURNED: f64 = 0.0524;
/// The student does not know the focal length. These are half and one and a half times
/// the width of a 16:9 picture, in half diagonals, each taken where it is the worse.
const WIDE: f64 = 0.87;
const LONG: f64 = 2.61;

/// What is uncertain about a correction: the six fitted numbers, the half of the tilt
/// that was not undone, a turn sideways, and a ruler that leans.
pub const DOUBTS: usize = 9;

/// Half the length of a short part of the ruler.
const NEAR: f64 = 0.05;

/// How to undo the lens and the tilt.
#[derive(Clone, Debug)]
pub struct Correction {
    numbers: Numbers,
    /// One standard error each.
    root: Matrix6<f64>,
    tilt: f64,
    turned: f64,
    shorter: f64,
    /// By how much the scale differs along the ruler, if clicks do not explain it.
    pub uneven: Option<f64>,
}

impl Correction {
    /// `rough` is how many times the usual error the clicks have.
    pub fn new(lens: Lens, found: &Fitted, rough: f64, uneven: Option<f64>) -> Self {
        let (mut numbers, mut root) = (found.numbers, found.root * rough);
        let half = Point::new(numbers[2], numbers[3]);
        // The tilt that there may be, which clicks can hide.
        let tilt = numbers[TILT].hypot(root.row(TILT).norm());
        let slope = tilt * LONG * lens.half_diagonal / half.length();
        let from_middle = Point::new(numbers[0], numbers[1]) - lens.centre;
        let beside =
            (from_middle.x * half.x + from_middle.y * half.y).abs() / half.length().powi(2);
        // A ruler that leans by itself looks shorter. Away from the middle of the picture,
        // it also looks longer or shorter for being seen from one side.
        let shorter = 1.0 - 1.0 / slope.hypot(1.0) + tilt * beside;
        numbers[TILT] /= 2.0;
        root.row_mut(TILT).scale_mut(0.5);
        Self {
            tilt: numbers[TILT],
            turned: TURNED * half.length() / (WIDE * lens.half_diagonal),
            numbers,
            root,
            shorter,
            uneven,
        }
    }

    /// How many clicks [`Ruler::set_by`](crate::measure::Ruler) should move to feel
    /// every doubt. Each stands for two of them.
    pub const CLICKS: usize = DOUBTS.div_ceil(2);

    /// The best guess.
    pub const SURE: [f64; DOUBTS] = [0.0; DOUBTS];

    /// How many standard errors of each doubt it is to move one of them. `error` is that of a
    /// click.
    pub fn moved(click: usize, by: Point, error: f64) -> [f64; DOUBTS] {
        std::array::from_fn(|doubt| match doubt.checked_sub(2 * click) {
            Some(0) => by.x / error,
            Some(1) => by.y / error,
            _ => 0.0,
        })
    }

    /// The lens, and the plane with real lengths, for doubts of that many standard
    /// errors.
    pub fn plane(&self, lens: Lens, length: f64, doubts: &[f64; DOUBTS]) -> (Lens, Matrix3<f64>) {
        let [a, b, c, d, e, f, tilt, turned, shorter] = *doubts;
        let mut n = self.numbers + self.root * Numbers::new(a, b, c, d, e, f);
        n[TILT] += self.tilt * tilt;
        let (half, turned) = (Point::new(n[2], n[3]), self.turned * turned);
        let k = length / (2.0 * half.length()) * (1.0 + self.shorter * shorter);
        // Things look larger towards the end that is nearer.
        let square = half.length().powi(2);
        let (gx, gy) = (
            -(n[TILT] * half.x + turned * half.y) / square,
            -(n[TILT] * half.y - turned * half.x) / square,
        );
        let plane = Matrix3::new(
            k,
            0.0,
            -k * n[0],
            0.0,
            -k,
            k * n[1],
            gx,
            gy,
            1.0 - gx * n[0] - gy * n[1],
        );
        let bulge = n[BULGE];
        (Lens { bulge, ..lens }, plane)
    }

    /// The largest error of the scale at the middle and the ends of the ruler, as a
    /// share.
    pub fn error(&self, lens: Lens) -> f64 {
        self.scale_error(lens, DOUBTS)
    }

    /// As [`Self::error`], from what the marks could have settled: all but the turn and
    /// the lean.
    pub fn marks_error(&self, lens: Lens) -> f64 {
        self.scale_error(lens, DOUBTS - 2)
    }

    /// From the first `count` doubts.
    fn scale_error(&self, lens: Lens, count: usize) -> f64 {
        const H: f64 = 0.01;
        let size = |doubts: &[f64; DOUBTS], [p, q]: [Point; 2]| {
            let (lens, plane) = self.plane(lens, 2.0, doubts);
            let real = |p| apply(&plane, lens.straighten(p));
            real(p).distance(real(q)) / (2.0 * NEAR)
        };
        let error = |pair| {
            let effect = |doubt: usize| {
                let by = |h: f64| std::array::from_fn(|i| if i == doubt { h } else { 0.0 });
                (size(&by(H), pair) - size(&by(-H), pair)) / (2.0 * H)
            };
            (0..count).map(|d| effect(d).powi(2)).sum::<f64>().sqrt()
        };
        let whole = Numbers::from_fn(|i, _| self.numbers[i] * if i == TILT { 2.0 } else { 1.0 });
        parts(lens, &whole)
            .into_iter()
            .map(error)
            .fold(0.0, f64::max)
    }
}

/// Where a short part of the ruler shows at its first mark, middle and last mark.
pub fn parts(lens: Lens, numbers: &Numbers) -> [[Point; 2]; 3] {
    [-1.0, 0.0, 1.0].map(|u| [u - NEAR, u + NEAR].map(|u| seen(lens, numbers, u)))
}
