//! A canvas to paint a laboratory on, one shape over another.

use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Colour, Noise};

/// How wide an edge is in the picture of a good camera, in pixels.
pub const SHARP: f64 = 1.5;

pub struct Canvas {
    width: usize,
    height: usize,
    data: Vec<Colour>,
}

/// How a shape covers what is behind it.
#[derive(Clone, Copy)]
pub struct Cover {
    /// Width of its edge in pixels. A shadow has a wide one.
    pub edge: f64,
    /// From 0 for glass to 1.
    pub strength: f64,
}

pub const SOLID: Cover = Cover {
    edge: SHARP,
    strength: 1.0,
};

impl Canvas {
    pub fn new(width: usize, height: usize, colour: Colour) -> Self {
        let data = vec![colour; width * height];
        Self {
            width,
            height,
            data,
        }
    }

    /// Paint all that is within `reach` of `middle` and less than nothing `outside`
    /// the shape.
    fn shape(
        &mut self,
        (middle, reach): (Point, f64),
        cover: Cover,
        outside: impl Fn(Point) -> f64,
        colour: impl Fn(Point) -> Colour,
    ) {
        let reach = reach + cover.edge;
        let range = |at: f64, size: usize| {
            let end = |v: f64| v.clamp(0.0, size as f64) as usize;
            end(at - reach)..end(at + reach + 1.0)
        };
        for j in range(middle.y, self.height) {
            for i in range(middle.x, self.width) {
                let p = Point::new(i as f64 + 0.5, j as f64 + 0.5);
                let part = (0.5 - outside(p) / cover.edge).clamp(0.0, 1.0) * cover.strength;
                if part > 0.0 {
                    let new = colour(p);
                    for (old, new) in self.data[j * self.width + i].iter_mut().zip(new) {
                        *old += part * (new - *old);
                    }
                }
            }
        }
    }

    /// A rectangle `half` as wide and high as this, turned about its middle.
    pub fn bar(&mut self, middle: Point, half: (f64, f64), turn: f64, cover: Cover, c: Colour) {
        let (sin, cos) = turn.sin_cos();
        let outside = |p: Point| {
            let q = p - middle;
            let (along, across) = (q.x * cos + q.y * sin, q.y * cos - q.x * sin);
            (along.abs() - half.0).max(across.abs() - half.1)
        };
        self.shape((middle, half.0.hypot(half.1)), cover, outside, |_| c);
    }

    /// A disc whose colour depends on the place in it, from -1 to 1 each way.
    pub fn disc(&mut self, at: Point, radius: f64, cover: Cover, c: impl Fn(Point) -> Colour) {
        let outside = |p: Point| p.distance(at) - radius;
        let place = |p: Point| c((p - at) * (1.0 / radius));
        self.shape((at, radius), cover, outside, place);
    }

    /// What a camera records in this light, which is a part of full light at each place.
    pub fn photo(&self, light: impl Fn(Point) -> f64, noise: f64, random: &mut Noise) -> Yuv {
        let mut store = |v: f64| (v + noise * random.gaussian()).round().clamp(0.0, 255.0) as u8;
        let mut data = Vec::with_capacity(Yuv::byte_len(self.width, self.height));
        for (k, colour) in self.data.iter().enumerate() {
            let p = Point::new((k % self.width) as f64, (k / self.width) as f64);
            data.push(store(colour[0] * light(p)));
        }
        for plane in [1, 2] {
            for j in (0..self.height).step_by(2) {
                for i in (0..self.width).step_by(2) {
                    data.push(store(self.data[j * self.width + i][plane]));
                }
            }
        }
        Yuv::new(self.width, self.height, data).unwrap()
    }
}
