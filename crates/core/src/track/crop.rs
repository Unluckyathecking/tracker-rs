//! Pieces of one image plane as smooth floating-point pictures.

use crate::geom::Point;
use crate::image::Yuv;

/// Picture pixels per crop pixel at the coarsest level allowed. Crop corners sit
/// on a grid of this size so that levels line up.
pub const GRID: i32 = 16;

/// Part of a picture. Crop pixel `(i, j)` covers a square of side `step` in
/// picture pixels whose corner is at `((left + i) * step, (top + j) * step)`.
#[derive(Clone, Debug)]
pub struct Crop {
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub height: usize,
    pub step: i32,
    pub data: Vec<f32>,
}

/// A box in picture pixels.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub centre: Point,
    pub half: f64,
}

impl Crop {
    /// Cut `region`, clipped to the picture, from a plane and smooth it a little.
    /// Smoothing by [1 2 1] tames noise and makes in-between values accurate.
    pub fn cut(image: &Yuv, plane: usize, region: Region) -> Self {
        let (bytes, plane_width, plane_height) = image.plane(plane);
        let step = if plane == 0 { 1 } else { 2 };
        let grid = GRID / step;
        let ends = |middle: f64, size: usize| {
            let scaled = |v: f64| (v / f64::from(step)).clamp(-1e6, 1e6);
            let low = (scaled(middle - region.half).floor() as i32).max(0);
            let low = (low.min(size as i32 - 1) / grid) * grid;
            let high = (scaled(middle + region.half).ceil() as i32).clamp(low + 1, size as i32);
            (low, (high - low) as usize)
        };
        let (left, width) = ends(region.centre.x, plane_width);
        let (top, height) = ends(region.centre.y, plane_height);
        let mut data = Vec::with_capacity(width * height);
        for j in 0..height {
            let start = (top as usize + j) * plane_width + left as usize;
            data.extend(bytes[start..start + width].iter().map(|b| f32::from(*b)));
        }
        Self {
            left,
            top,
            width,
            height,
            step,
            data,
        }
        .smoothed()
    }

    /// The region at full detail, then halved again and again.
    pub fn pyramid(image: &Yuv, plane: usize, region: Region, levels: usize) -> Vec<Self> {
        let mut crops = vec![Self::cut(image, plane, region)];
        while crops.len() < levels {
            crops.push(crops[crops.len() - 1].halved());
        }
        crops
    }

    fn smoothed(self) -> Self {
        let (w, h) = (self.width, self.height);
        let mut across = self.data.clone();
        for (from, to) in self.data.chunks_exact(w).zip(across.chunks_exact_mut(w)) {
            for ((t, a), (b, c)) in to[1..]
                .iter_mut()
                .zip(from)
                .zip(from.iter().skip(1).zip(from.iter().skip(2)))
            {
                *t = 0.25 * a + 0.5 * b + 0.25 * c;
            }
        }
        let mut data = across.clone();
        for j in 1..h.saturating_sub(1) {
            let rows = &across[(j - 1) * w..(j + 2) * w];
            for (i, t) in data[j * w..(j + 1) * w].iter_mut().enumerate() {
                *t = 0.25 * rows[i] + 0.5 * rows[i + w] + 0.25 * rows[i + 2 * w];
            }
        }
        Self { data, ..self }
    }

    /// Average squares of four into one. An odd last row or column is dropped.
    pub fn halved(&self) -> Self {
        let (w, h) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let at = |i: usize, j: usize| {
            self.data[j.min(self.height - 1) * self.width + i.min(self.width - 1)]
        };
        let mut data = Vec::with_capacity(w * h);
        for j in 0..h {
            for i in 0..w {
                let (a, b) = (2 * i, 2 * j);
                data.push(0.25 * (at(a, b) + at(a + 1, b) + at(a, b + 1) + at(a + 1, b + 1)));
            }
        }
        Self {
            left: self.left / 2,
            top: self.top / 2,
            width: w,
            height: h,
            step: 2 * self.step,
            data,
        }
    }

    /// Crop coordinates, in which whole numbers are pixel centres.
    pub fn inside(&self, p: Point) -> (f32, f32) {
        let step = f64::from(self.step);
        (
            (p.x / step - f64::from(self.left) - 0.5) as f32,
            (p.y / step - f64::from(self.top) - 0.5) as f32,
        )
    }

    /// Picture position of the centre of crop pixel `(i, j)`.
    pub fn centre_of(&self, i: usize, j: usize) -> Point {
        let step = f64::from(self.step);
        Point::new(
            (f64::from(self.left) + i as f64 + 0.5) * step,
            (f64::from(self.top) + j as f64 + 0.5) * step,
        )
    }

    /// Value at crop coordinates between the four nearest pixels.
    pub fn linear(&self, x: f32, y: f32) -> f32 {
        let at = |i: f32, j: f32| {
            let i = i.clamp(0.0, (self.width - 1) as f32) as usize;
            let j = j.clamp(0.0, (self.height - 1) as f32) as usize;
            self.data[j * self.width + i]
        };
        let (i, j) = (x.floor(), y.floor());
        let (u, v) = (x - i, y - j);
        let above = at(i, j) * (1.0 - u) + at(i + 1.0, j) * u;
        let below = at(i, j + 1.0) * (1.0 - u) + at(i + 1.0, j + 1.0) * u;
        above * (1.0 - v) + below * v
    }

    /// Value at crop coordinates by cubic interpolation (Keys 1981). Edge values
    /// extend outwards.
    pub fn cubic(&self, x: f32, y: f32) -> f32 {
        let (i, j) = (x.floor(), y.floor());
        let (wx, wy) = (keys(x - i), keys(y - j));
        let (i, j) = (i as i32 - 1, j as i32 - 1);
        let (w, h) = (self.width as i32, self.height as i32);
        if i >= 0 && j >= 0 && i + 4 <= w && j + 4 <= h {
            let mut sum = 0.0;
            for (row, ky) in wy.iter().enumerate() {
                let start = (j as usize + row) * self.width + i as usize;
                let v = &self.data[start..start + 4];
                sum += ky * (wx[0] * v[0] + wx[1] * v[1] + wx[2] * v[2] + wx[3] * v[3]);
            }
            return sum;
        }
        let mut sum = 0.0;
        for (row, ky) in wy.iter().enumerate() {
            let y = (j + row as i32).clamp(0, h - 1) as usize;
            for (column, kx) in wx.iter().enumerate() {
                let x = (i + column as i32).clamp(0, w - 1) as usize;
                sum += ky * kx * self.data[y * self.width + x];
            }
        }
        sum
    }
}

fn keys(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(width: usize, height: usize) -> Yuv {
        let mut data = vec![128; Yuv::byte_len(width, height)];
        for j in 0..height {
            for i in 0..width {
                data[j * width + i] = (2 * i + 3 * j) as u8;
            }
        }
        Yuv::new(width, height, data).unwrap()
    }

    #[test]
    fn a_pixel_centre_is_half_a_pixel_in() {
        let region = Region {
            centre: Point::new(30.0, 20.0),
            half: 14.0,
        };
        let crop = Crop::cut(&ramp(64, 48), 0, region);
        // Brightness 2 i + 3 j at the centre (i + 0.5, j + 0.5).
        let expect = |p: Point| 2.0 * (p.x - 0.5) + 3.0 * (p.y - 0.5);
        for p in [Point::new(30.5, 20.5), Point::new(27.8, 22.1)] {
            let (x, y) = crop.inside(p);
            assert!((f64::from(crop.cubic(x, y)) - expect(p)).abs() < 1e-3);
            // Halving keeps positions.
            let half = crop.halved();
            let (x, y) = half.inside(p);
            assert!((f64::from(half.cubic(x, y)) - expect(p)).abs() < 1e-3);
        }
    }

    #[test]
    fn regions_beyond_the_picture_are_clipped() {
        let far = Region {
            centre: Point::new(-500.0, 9e9),
            half: 10.0,
        };
        for plane in 0..3 {
            let crop = Crop::cut(&ramp(33, 17), plane, far);
            assert!(crop.width >= 1 && crop.height >= 1);
            assert!(crop.cubic(-3.0, 90.0).is_finite());
            assert!(crop.halved().halved().halved().data[0].is_finite());
        }
    }
}
