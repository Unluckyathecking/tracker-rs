//! A block that slides along a ramp, as in a school film.

use super::Noise;
use crate::geom::Point;
use crate::image::Yuv;

/// A turned box on a ramp, before a wall. Lengths are along the ramp from the middle of the
/// block at the start, or down from it.
#[derive(Clone, Debug)]
pub struct Slide {
    pub width: usize,
    pub height: usize,
    /// Half the length and half the height of the block.
    pub half: Point,
    /// Of the ramp, in radians.
    pub slope: f64,
    /// Middle of the circle that a student draws on the block, from the block's own, and its
    /// radius.
    pub drag: (Point, f64),
    /// How many pictures there are.
    pub pictures: usize,
    start: Point,
    /// Pixels per picture at the start, and more in each.
    speed: f64,
    gain: f64,
    look: Look,
    /// Share of the time that the shutter is open.
    open: f64,
    noise: f64,
    seed: u64,
}

/// Greys, and what is on the block.
#[derive(Clone, Debug)]
struct Look {
    wall: f64,
    ramp: f64,
    block: f64,
    /// Strength of the pattern on the wall, on the ramp and on the block.
    patterns: [f64; 3],
    /// Waves in each pattern: across, down and where they begin.
    waves: [[(f64, f64, f64); 4]; 3],
    /// A label: from the middle, half its size, and its grey.
    label: Option<(Point, Point, f64)>,
    /// How much of the ramp is seen under the block, in heights of the block.
    thick: f64,
    /// Where the finger behind the block is, half its thickness, and how fast it goes back.
    hand: Option<(f64, f64, f64)>,
}

impl Slide {
    /// Another film for each seed.
    pub fn new(seed: u64) -> Self {
        let mut random = Noise::new(seed << 20);
        let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
        let (width, height) = (640, 400);
        let high = within(12.0, 32.0);
        let half = Point::new(high * within(1.15, 3.2), high);
        let slope = within(0.1, 0.6);
        let start = Point::new(half.length() + 12.0, half.length() + 18.0);
        let wall = within(110.0, 220.0);
        // Neither the block nor the ramp may vanish in what is beside it.
        let away = |from: f64, by: f64| if from > 128.0 { from - by } else { from + by };
        let block = away(wall, within(45.0, 100.0));
        let ramp = 0.5 * (wall + block) + within(-12.0, 12.0);
        let mut wave = |least: f64, most: f64| {
            let (length, way) = (within(least, most), within(0.0, std::f64::consts::TAU));
            let turns = std::f64::consts::TAU / length;
            (turns * way.cos(), turns * way.sin(), within(0.0, 6.0))
        };
        let waves = [0, 1, 2].map(|_| std::array::from_fn(|k| wave(7.0 + 9.0 * k as f64, 60.0)));
        let has = [0.0; 3].map(|_| within(0.0, 1.0));
        let label = (has[0] < 0.5).then(|| {
            let size = Point::new(half.x * within(0.1, 0.4), half.y * within(0.15, 0.4));
            let at = Point::new(half.x * within(-0.5, 0.5), half.y * within(-0.4, 0.4));
            (at, size, away(block, within(25.0, 70.0)))
        });
        let hand = (has[1] < 0.4).then(|| {
            let thick = high * within(0.2, 0.45);
            (-half.x - thick, thick, within(0.5, 3.0))
        });
        let radius = match within(0.0, 3.0) as usize {
            0 => half.y,
            1 => half.x,
            _ => within(half.y, half.x),
        };
        let off = Point::new(half.x * within(-0.15, 0.15), half.y * within(-0.15, 0.15));
        let mut film = Self {
            width,
            height,
            half,
            slope,
            drag: (off.rotated(slope), radius * within(0.85, 1.0)),
            pictures: 1,
            start,
            speed: within(0.0, 2.0),
            gain: high / 30.0 * within(0.4, 2.5),
            look: Look {
                wall,
                ramp,
                block,
                patterns: [within(0.0, 10.0), within(0.0, 14.0), within(0.0, 10.0)],
                waves,
                label,
                thick: if has[2] < 0.5 { within(0.3, 1.2) } else { 99.0 },
                hand,
            },
            open: within(0.0, 0.6),
            noise: within(0.5, 4.0),
            seed,
        };
        let is_in = |at: Point| {
            at.x + half.length() + 6.0 < width as f64 && at.y + half.length() + 6.0 < height as f64
        };
        film.pictures = (0..30)
            .take_while(|k| is_in(film.at(f64::from(*k))))
            .count();
        film
    }

    fn moved(&self, k: f64) -> f64 {
        self.speed * k + 0.5 * self.gain * k * k
    }

    /// Middle of the block in picture `k`.
    pub fn at(&self, k: f64) -> Point {
        self.start + Point::new(self.moved(k), 0.0).rotated(self.slope)
    }

    fn grey(&self, own: Point, k: f64) -> f64 {
        let look = &self.look;
        let pattern = |which: usize, x: f64, y: f64| {
            let sum: f64 = look.waves[which]
                .iter()
                .map(|(across, down, begin)| (across * x + down * y + begin).sin())
                .sum();
            0.5 * look.patterns[which] * sum
        };
        let on = Point::new(own.x - self.moved(k), own.y);
        if on.x.abs() < self.half.x && on.y.abs() < self.half.y {
            let label = look.label.filter(|(at, size, _)| {
                (on.x - at.x).abs() < size.x && (on.y - at.y).abs() < size.y
            });
            return label.map_or(look.block, |(.., grey)| grey) + pattern(2, on.x, on.y);
        }
        if let Some((x, thick, back)) = look.hand
            && (own.x - x + back * k).abs() < thick
            && own.y < 0.3 * self.half.y
        {
            return 0.5 * (look.wall + look.block);
        }
        let under = (own.y - self.half.y) / self.half.y;
        if (0.0..look.thick).contains(&under) {
            look.ramp + pattern(1, own.x, own.y)
        } else {
            look.wall + pattern(0, own.x, own.y)
        }
    }

    /// Picture `k`, with each part of a pixel at its own moment while the shutter is open.
    pub fn picture(&self, k: usize) -> Yuv {
        const SIDE: usize = 3;
        let mut noise = Noise::new(self.seed << 20 | (k as u64 + 1));
        let (sin, cos) = (-self.slope).sin_cos();
        let mut data = Vec::with_capacity(Yuv::byte_len(self.width, self.height));
        for j in 0..self.height {
            for i in 0..self.width {
                let mut sum = 0.0;
                for part in 0..SIDE * SIDE {
                    let place = |n: usize| (n as f64 + 0.5) / SIDE as f64;
                    let x = i as f64 + place(part % SIDE) - self.start.x;
                    let y = j as f64 + place(part / SIDE) - self.start.y;
                    // Spread over the pixel, so that no side of it is always late.
                    let late = (part * 5 % 9) as f64 / 8.0 - 0.5;
                    let own = Point::new(cos * x - sin * y, sin * x + cos * y);
                    sum += self.grey(own, (k as f64 + self.open * late).max(0.0));
                }
                let grey = sum / (SIDE * SIDE) as f64 + self.noise * noise.gaussian();
                data.push(grey.round().clamp(0.0, 255.0) as u8);
            }
        }
        data.resize(Yuv::byte_len(self.width, self.height), 128);
        Yuv {
            width: self.width,
            height: self.height,
            data,
        }
    }
}
