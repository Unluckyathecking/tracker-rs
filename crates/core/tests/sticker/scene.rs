//! A block that slides along a straight line, with and without a round sticker on its side.

use std::f64::consts::TAU;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;

/// Widths of the sticker in pixels, and largest steps between two pictures in its widths.
pub const SIZES: [(f64, f64); 5] = [
    (4.0, 8.0),
    (8.0, 12.0),
    (12.0, 18.0),
    (18.0, 28.0),
    (28.0, 60.0),
];
pub const STEPS: [(f64, f64); 4] = [(0.0, 0.5), (0.5, 1.0), (1.0, 2.0), (2.0, 4.0)];

const PICTURES: [(usize, usize); 3] = [(854, 480), (1280, 720), (1920, 1080)];
const FEWEST: usize = 12;
const MOST: usize = 120;
/// Shortest way that it goes, in metres.
const LEAST_WAY: f64 = 0.2;
const STRONG: f64 = 40.0;
const FAINTEST: f64 = 12.0;
/// How far the block stands out from the wall in some plane, at the least.
const BLOCK_STANDS_OUT: f64 = 35.0;

const STICKERS: [[f64; 3]; 18] = [
    [200.0, 30.0, 35.0],
    [20.0, 150.0, 70.0],
    [25.0, 80.0, 180.0],
    [245.0, 215.0, 30.0],
    [240.0, 120.0, 20.0],
    [235.0, 70.0, 140.0],
    [25.0, 25.0, 25.0],
    [240.0, 240.0, 240.0],
    // Pale and dull ones.
    [235.0, 220.0, 180.0],
    [190.0, 210.0, 230.0],
    [195.0, 220.0, 190.0],
    [235.0, 200.0, 205.0],
    [180.0, 150.0, 115.0],
    [105.0, 75.0, 50.0],
    [70.0, 70.0, 70.0],
    [185.0, 185.0, 185.0],
    [150.0, 110.0, 80.0],
    [100.0, 110.0, 120.0],
];
const BLOCKS: [[f64; 3]; 5] = [
    [200.0, 165.0, 115.0],
    [120.0, 80.0, 50.0],
    [130.0, 130.0, 130.0],
    [40.0, 40.0, 40.0],
    [225.0, 225.0, 225.0],
];

/// As video files keep it: brightness and two colours (BT.709).
fn yuv([r, g, b]: [f64; 3]) -> [f64; 3] {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    [
        16.0 + 219.0 * y,
        128.0 + 224.0 * (b - y) / 1.8556,
        128.0 + 224.0 * (r - y) / 1.5748,
    ]
}

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max)
}

pub struct Scene {
    pub width: usize,
    pub height: usize,
    pub rate: f64,
    /// Width of the sticker, and length and height of the block, in pixels.
    pub sticker: f64,
    pub length: f64,
    pub tall: f64,
    /// Anticlockwise tilt of the line that it slides along.
    pub angle: f64,
    /// Along the axis, in pixels, seconds and squares of them.
    pub speed: f64,
    pub acceleration: f64,
    pub start: Point,
    /// Seconds for which the shutter is open.
    pub open: f64,
    pub count: usize,
    /// Largest step between two pictures in widths of the sticker.
    pub step: f64,
    pub contrast: f64,
    colours: Colours,
    seed: u64,
}

struct Colours {
    sticker: [f64; 3],
    block: [f64; 3],
    wall: [f64; 3],
    bench: [f64; 3],
    grain: f64,
    texture: f64,
    noise: f64,
    /// Share by which the right end is brighter than the left.
    light: f64,
    packed: Option<f32>,
}

/// None if nothing in the ranges falls into the group.
pub fn scene(seed: u64, size: usize, step: usize, strong: bool, pushed: bool) -> Option<Scene> {
    let mut random = Noise::new(seed.wrapping_mul(0x5851_F42D_4C95_7F2D));
    let mut moving =
        (0..400_000).find_map(|_| movement(&mut random, pushed, SIZES[size], STEPS[step]))?;
    let (colours, contrast) = (0..100_000).find_map(|_| colours(&mut random, strong))?;
    moving.colours = colours;
    moving.contrast = contrast;
    moving.seed = seed;
    Some(moving)
}

fn movement(random: &mut Noise, pushed: bool, size: (f64, f64), step: (f64, f64)) -> Option<Scene> {
    let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
    let (width, height) = PICTURES[within(0.0, 3.0) as usize];
    let rate = if within(0.0, 1.0) < 0.5 { 30.0 } else { 60.0 };
    let metre = width as f64 / within(0.8, 2.0);
    let long = within(0.10, 0.20);
    let tall = long * within(0.25, 0.5);
    let wide = within(0.008, 0.025);
    let sticker = wide * metre;
    if !(size.0..size.1).contains(&sticker) || wide > 0.9 * tall {
        return None;
    }
    let right = if within(0.0, 1.0) < 0.5 { 1.0 } else { -1.0 };
    let (speed, gain, tilt) = if pushed {
        (within(0.3, 3.0), -within(1.5, 4.0), 0.0)
    } else {
        (0.0, within(0.5, 3.0), within(5.0, 25.0f64).to_radians())
    };
    // Shutters are set in steps of equal ratio.
    let open = within((1e-3f64).ln(), (1.0f64 / 60.0).ln()).exp();
    let from = (0.5 * long + within(0.01, 0.1)) * metre;
    let (w, h) = (width as f64, height as f64);
    let x = if right > 0.0 { from } else { w - from };
    let y = h * within(0.3, 0.7);
    let mut scene = Scene {
        width,
        height,
        rate,
        sticker,
        length: long * metre,
        tall: tall * metre,
        // Down the slope, whichever way it goes.
        angle: -right * tilt,
        speed: right * speed * metre,
        acceleration: right * gain * metre,
        start: Point::new(x, y),
        open,
        count: 0,
        step: 0.0,
        contrast: 0.0,
        colours: Colours::none(),
        seed: 0,
    };
    let half = 0.5 * scene.length.hypot(scene.tall) + 3.0;
    let is_inside = |p: Point| p.x > half && p.y > half && p.x < w - half && p.y < h - half;
    // A block that was pushed stays where it stops, which is another motion.
    let is_sliding = |k: usize| {
        let t = (k as f64) / rate + 0.5 * open;
        !pushed || speed + gain * t > 0.0
    };
    if !pushed {
        // Already let go when the shutter first opens.
        let t = 0.5 * open;
        scene.start = scene.start + scene.along(0.5 * scene.acceleration * t * t);
        scene.speed = scene.acceleration * t;
    }
    // The clip can end while it still slides.
    let most = within((FEWEST as f64).ln(), (MOST as f64).ln()).exp() as usize;
    scene.count = (0..most)
        .take_while(|k| is_sliding(*k) && is_inside(scene.at(*k as f64 / rate)))
        .count();
    if scene.count < FEWEST {
        return None;
    }
    let last = scene.at((scene.count - 1) as f64 / rate);
    if last.distance(scene.start) < LEAST_WAY * metre {
        return None;
    }
    let steps = (1..scene.count).map(|k| {
        let (a, b) = (scene.at((k - 1) as f64 / rate), scene.at(k as f64 / rate));
        a.distance(b) / sticker
    });
    scene.step = steps.fold(0.0, f64::max);
    (scene.step > step.0 && scene.step <= step.1).then_some(scene)
}

fn colours(random: &mut Noise, strong: bool) -> Option<(Colours, f64)> {
    let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
    let shade = |[r, g, b]: [f64; 3], by: f64| yuv([r * by, g * by, b * by]);
    let block = shade(BLOCKS[within(0.0, 5.0) as usize], within(0.6, 1.0));
    let sticker = shade(STICKERS[within(0.0, 18.0) as usize], within(0.6, 1.0));
    let wall = [within(70.0, 180.0), 128.0, 128.0];
    let bench = [
        wall[0] + within(20.0, 60.0) * if within(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 },
        128.0,
        128.0,
    ];
    let contrast = apart(sticker, block);
    let fits = if strong {
        contrast >= STRONG
    } else {
        (FAINTEST..STRONG).contains(&contrast)
    };
    if !fits || apart(block, wall) < BLOCK_STANDS_OUT {
        return None;
    }
    let colours = Colours {
        sticker,
        block,
        wall,
        bench,
        grain: if within(0.0, 1.0) < 0.5 {
            0.0
        } else {
            within(4.0, 12.0)
        },
        texture: within(0.0, 12.0),
        noise: within(0.5, 3.0),
        light: within(-0.15, 0.15),
        packed: (within(0.0, 1.0) < 0.5).then_some(within(14.0, 30.0) as f32),
    };
    Some((colours, contrast))
}

impl Colours {
    fn none() -> Self {
        Self {
            sticker: [0.0; 3],
            block: [0.0; 3],
            wall: [0.0; 3],
            bench: [0.0; 3],
            grain: 0.0,
            texture: 0.0,
            noise: 0.0,
            light: 0.0,
            packed: None,
        }
    }
}

impl Scene {
    /// So far along the line that it slides on. In pictures y goes down.
    pub fn along(&self, s: f64) -> Point {
        Point::new(s * self.angle.cos(), -s * self.angle.sin())
    }

    /// The middle of the sticker, and of the block.
    pub fn at(&self, t: f64) -> Point {
        self.start + self.along(self.speed * t + 0.5 * self.acceleration * t * t)
    }

    /// Its speed in the last picture, in pixels a second.
    pub fn pace_at_end(&self) -> f64 {
        (self.speed + self.acceleration * (self.count - 1) as f64 / self.rate).abs()
    }

    /// What doesn't change from picture to picture, for each plane.
    pub fn behind(&self) -> [Vec<f32>; 3] {
        let c = &self.colours;
        [0, 1, 2].map(|plane| {
            let size = if plane == 0 { 1 } else { 2 };
            let (w, h) = (self.width / size, self.height / size);
            let mut values = Vec::with_capacity(w * h);
            for j in 0..h {
                for i in 0..w {
                    let p = Point::new(i as f64 + 0.5, j as f64 + 0.5) * size as f64;
                    let own = self.own(p, self.start);
                    let bench = soft((own.y - 0.5 * self.tall) / size as f64);
                    let mut value = c.wall[plane] + bench * (c.bench[plane] - c.wall[plane]);
                    if plane == 0 {
                        value += c.texture
                            * ((0.11 * p.x + 0.05 * p.y).sin() + (0.13 * p.y - 0.04 * p.x).sin())
                            / 1.5;
                    }
                    values.push(value as f32);
                }
            }
            values
        })
    }

    /// Seen from the block: x along the line it slides on, y down from it.
    fn own(&self, p: Point, centre: Point) -> Point {
        let away = p - centre;
        let (sin, cos) = self.angle.sin_cos();
        Point::new(away.x * cos - away.y * sin, away.x * sin + away.y * cos)
    }

    /// A picture with the sticker and one without, alike in everything else.
    pub fn pictures(&self, behind: &[Vec<f32>; 3], k: usize, grit: &[f32]) -> [Yuv; 2] {
        let t = k as f64 / self.rate;
        let ends = [-0.5, 0.5].map(|l| self.at(t + l * self.open));
        let swept = ends[0].distance(ends[1]);
        let count = (swept / 0.7).ceil().clamp(1.0, 40.0) as usize;
        let spread = (swept / count as f64).max(1.0);
        let poses: Vec<Point> = (0..count)
            .map(|n| self.at(t + self.open * ((n as f64 + 0.5) / count as f64 - 0.5)))
            .collect();
        let mut data = [Vec::new(), Vec::new()];
        for plane in 0..3 {
            let size = if plane == 0 { 1 } else { 2 };
            let (w, h) = (self.width / size, self.height / size);
            let mut with = behind[plane].clone();
            let mut without = with.clone();
            let far = 0.5 * self.length.hypot(self.tall) + 0.5 * swept + 4.0;
            let middle = self.at(t);
            let range = |c: f64, n: usize| {
                let from = ((c - far) / size as f64).max(0.0) as usize;
                from..(((c + far) / size as f64).max(0.0) as usize + 1).min(n)
            };
            for j in range(middle.y, h) {
                for i in range(middle.x, w) {
                    let p = Point::new(i as f64 + 0.5, j as f64 + 0.5) * size as f64;
                    let back = f64::from(behind[plane][j * w + i]);
                    let own = self.own(p, middle);
                    if own.y.abs() > 0.5 * self.tall + 3.0
                        || own.x.abs() > 0.5 * (self.length + swept) + 6.0
                    {
                        continue;
                    }
                    let both = self.seen(plane, p, back, &poses, (spread, size as f64));
                    with[j * w + i] = both[0] as f32;
                    without[j * w + i] = both[1] as f32;
                }
            }
            for (values, data) in [with, without].iter_mut().zip(&mut data) {
                let mut random = Noise::new((self.seed * 1000 + k as u64) * 3 + plane as u64);
                self.finish(plane, values, (w, h), grit, &mut random, data);
            }
        }
        data.map(|data| Yuv::new(self.width, self.height, data).unwrap())
    }

    /// One place with the sticker and without, while the shutter is open.
    fn seen(
        &self,
        plane: usize,
        p: Point,
        back: f64,
        poses: &[Point],
        (spread, size): (f64, f64),
    ) -> [f64; 2] {
        let spread = spread.max(size);
        let c = &self.colours;
        let mut sum = [0.0; 2];
        for centre in poses {
            let own = self.own(p, *centre);
            let cover = soft((0.5 * self.length - own.x.abs()) / spread)
                * soft((0.5 * self.tall - own.y.abs()) / size);
            let grain = if plane == 0 && c.grain > 0.0 {
                let bend = 2.0 * (0.02 * own.x + self.seed as f64).sin();
                c.grain * (TAU * (own.y + bend) / (0.23 * self.tall)).sin()
            } else {
                0.0
            };
            let block = c.block[plane] + grain;
            let on = soft((0.5 * self.sticker - own.length()) / spread);
            let stuck = block + on * (c.sticker[plane] - block);
            sum[0] += back + cover * (stuck - back);
            sum[1] += back + cover * (block - back);
        }
        sum.map(|s| s / poses.len() as f64)
    }

    /// Light, noise and what a video file does to it.
    fn finish(
        &self,
        plane: usize,
        values: &mut [f32],
        (w, h): (usize, usize),
        grit: &[f32],
        random: &mut Noise,
        data: &mut Vec<u8>,
    ) {
        let c = &self.colours;
        let dark = if plane == 0 { 16.0 } else { 128.0 };
        let light: Vec<f32> = (0..w)
            .map(|i| (1.0 + c.light * ((i as f64 + 0.5) / w as f64 - 0.5)) as f32)
            .collect();
        let noise = c.noise as f32;
        for row in values.chunks_exact_mut(w) {
            let from = (random.uniform() * (grit.len() - w) as f64) as usize;
            for ((v, light), grit) in row.iter_mut().zip(&light).zip(&grit[from..]) {
                *v = dark + (*v - dark) * light + noise * grit;
            }
        }
        if let Some(step) = c.packed {
            pack(values, w, h, step);
        }
        data.extend(values.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
    }
}

/// From 0 to 1 across one pixel at an edge.
fn soft(d: f64) -> f64 {
    (d + 0.5).clamp(0.0, 1.0)
}

/// Round the waves in every block of 8 by 8, the finer ones more, as video files do.
fn pack(values: &mut [f32], w: usize, h: usize, step: f32) {
    let wave: [[f32; 8]; 8] = std::array::from_fn(|u| {
        let scale = if u == 0 { (1.0f64 / 8.0).sqrt() } else { 0.5 };
        std::array::from_fn(|x| (scale * ((2 * x + 1) as f64 * u as f64 * TAU / 32.0).cos()) as f32)
    });
    let back: [[f32; 8]; 8] = std::array::from_fn(|x| std::array::from_fn(|u| wave[u][x]));
    for top in (0..h / 8).map(|j| 8 * j) {
        for left in (0..w / 8).map(|i| 8 * i) {
            let block: [[f32; 8]; 8] =
                std::array::from_fn(|y| std::array::from_fn(|x| values[(top + y) * w + left + x]));
            let mut waves = times(&times(&wave, &block), &back);
            for (v, row) in waves.iter_mut().enumerate() {
                for (u, cell) in row.iter_mut().enumerate() {
                    let q = step * (1.0 + 0.25 * (u + v) as f32);
                    *cell = (*cell / q).round() * q;
                }
            }
            let block = times(&times(&back, &waves), &wave);
            for (y, row) in block.iter().enumerate() {
                values[(top + y) * w + left..][..8].copy_from_slice(row);
            }
        }
    }
}

fn times(a: &[[f32; 8]; 8], b: &[[f32; 8]; 8]) -> [[f32; 8]; 8] {
    let mut out = [[0.0; 8]; 8];
    for (out, a) in out.iter_mut().zip(a) {
        for (a, b) in a.iter().zip(b) {
            for (out, b) in out.iter_mut().zip(b) {
                *out += a * b;
            }
        }
    }
    out
}
