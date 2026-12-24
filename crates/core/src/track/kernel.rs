//! Finding likely places by normalised cross-correlation.

use super::crop::Crop;
use super::pattern::{NONE, weight};
use super::view::Pose;
use crate::geom::Point;

/// A place worth refining.
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub centre: Point,
    pub score: f64,
}

/// The disc at one level, ready for normalised cross-correlation.
pub struct Kernel {
    half: usize,
    side: usize,
    /// Weight times value, with weighted mean zero and unit energy.
    shape: Vec<f32>,
    weights: Vec<f32>,
}

impl Kernel {
    pub fn new(level: &Crop, middle: Point, radius: f64, look: Pose) -> Self {
        let step = f64::from(level.step);
        let reach = radius * look.size;
        let half = (NONE * reach / step).ceil().max(1.0) as usize;
        let side = 2 * half + 1;
        let back = Pose {
            centre: middle,
            angle: -look.angle,
            size: 1.0 / look.size,
        };
        let mut weights = Vec::with_capacity(side * side);
        let mut values = Vec::with_capacity(side * side);
        for j in 0..side {
            for i in 0..side {
                let offset = Point::new(i as f64 - half as f64, j as f64 - half as f64) * step;
                weights.push(weight(offset.length() / reach) as f32);
                let (x, y) = level.inside(back.place(offset));
                values.push(level.cubic(x, y));
            }
        }
        let total: f32 = weights.iter().sum();
        let mean = weights.iter().zip(&values).map(|(w, v)| w * v).sum::<f32>() / total;
        let energy: f32 = weights
            .iter()
            .zip(&values)
            .map(|(w, v)| w * (v - mean).powi(2))
            .sum();
        let scale = 1.0 / energy.max(1e-6).sqrt();
        Self {
            half,
            side,
            shape: weights
                .iter()
                .zip(&values)
                .map(|(w, v)| w * (v - mean) * scale)
                .collect(),
            weights: weights.iter().map(|w| w / total.sqrt()).collect(),
        }
    }

    /// Best places for the disc within `reach` of `near`, at least `apart` from
    /// each other. A far match must be a little better than a near one.
    pub fn search(&self, crop: &Crop, near: Point, reach: f64, apart: f64) -> Vec<Candidate> {
        const MOST: usize = 3;
        const FAR_COST: f32 = 0.1;
        let step = f64::from(crop.step);
        let (x, y) = crop.inside(near);
        let span = (reach / step) as f32;
        let range = |c: f32, size: usize| {
            let low = (c - span).round().max(self.half as f32) as usize;
            let high = (c + span).round().min(size as f32 - self.half as f32 - 1.0);
            low..(high.max(-1.0) + 1.0) as usize
        };
        let (columns, rows) = (range(x, crop.width), range(y, crop.height));
        if columns.is_empty() || rows.is_empty() {
            return Vec::new();
        }
        let across = columns.len();
        let mut scores = self.correlate(crop, &columns, &rows);
        let place = |k: usize| crop.centre_of(columns.start + k % across, rows.start + k / across);
        for (k, s) in scores.iter_mut().enumerate() {
            let far = place(k).distance(near) / reach.max(1.0);
            *s -= FAR_COST * (far.min(1.0) as f32).powi(2);
        }
        let mut found = Vec::new();
        while found.len() < MOST {
            let Some((k, score)) = scores
                .iter()
                .copied()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, s)| *s > 0.0)
            else {
                break;
            };
            let centre = place(k);
            found.push(Candidate {
                centre,
                score: f64::from(score),
            });
            for (k, s) in scores.iter_mut().enumerate() {
                if place(k).distance(centre) <= apart {
                    *s = f32::NEG_INFINITY;
                }
            }
        }
        found
    }

    /// Weighted normalised cross-correlation at every place in the ranges.
    fn correlate(
        &self,
        crop: &Crop,
        columns: &std::ops::Range<usize>,
        rows: &std::ops::Range<usize>,
    ) -> Vec<f32> {
        let across = columns.len();
        let norm: f32 = self.weights.iter().sum();
        let mut scores = Vec::with_capacity(across * rows.len());
        let (mut both, mut first, mut second) = (
            vec![0.0f32; across],
            vec![0.0f32; across],
            vec![0.0f32; across],
        );
        for row in rows.clone() {
            both.fill(0.0);
            first.fill(0.0);
            second.fill(0.0);
            for j in 0..self.side {
                let line = &crop.data[(row + j - self.half) * crop.width..][..crop.width];
                for i in 0..self.side {
                    let (k, w) = (
                        self.shape[j * self.side + i],
                        self.weights[j * self.side + i],
                    );
                    if w == 0.0 {
                        continue;
                    }
                    let start = columns.start + i - self.half;
                    let pixels = &line[start..start + across];
                    for (((b, f), s), p) in
                        both.iter_mut().zip(&mut first).zip(&mut second).zip(pixels)
                    {
                        *b += k * p;
                        *f += w * p;
                        *s += w * p * p;
                    }
                }
            }
            // `weights` sum to `norm`, whose square is the plain total weight.
            scores.extend(both.iter().zip(&first).zip(&second).map(|((b, f), s)| {
                let energy = (s - f * f / norm) * norm;
                if energy > 1e-3 {
                    b / energy.sqrt()
                } else {
                    0.0
                }
            }));
        }
        scores
    }
}
