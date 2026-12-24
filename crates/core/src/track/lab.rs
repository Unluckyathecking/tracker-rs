//! Throwaway switches and readings.
use super::crop::{Crop, Region};
use crate::geom::Point;
use crate::image::Yuv;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default)]
pub struct Switches {
    pub no_careful: bool,
    pub no_renew: bool,
    pub truth: Option<Point>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said {
    /// Uncertainty in the worst direction, with misfits taken as linked over 3 pixels
    /// and over a 4th, 8th and 16th of the way round.
    pub own: f64,
    pub sectors: [f64; 3],
    pub gain: f64,
    pub misfit: f64,
    pub steps: f64,
}

/// What the last search saw: score and best rival, for the first and the recent view.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search {
    pub anchor: (f64, f64),
    pub recent: (f64, f64),
    pub by_recent: bool,
}

thread_local! {
    pub static SWITCHES: Cell<Switches> = Cell::default();
    pub static SEARCH: Cell<Search> = Cell::default();
    pub static LAST: Cell<(Said, f64)> = Cell::default();
    pub static FIND: Cell<(f64, f64)> = Cell::default();
}

thread_local! {
    pub static STREAK: Cell<[f64; 8]> = Cell::default();
}

/// How like itself what is in a circle is when moved by a share of its radius, in the
/// direction where it changes least. Correlation over the part of the disc `reach`.
fn moved(crop: &Crop, centre: Point, radius: f64, share: f64, reach: f64, noise: f64) -> f64 {
    let at = |p: Point| {
        let (x, y) = crop.inside(p);
        f64::from(crop.linear(x, y))
    };
    let step = radius / 10.0;
    let n = (10.0 * reach).ceil() as i32;
    let places: Vec<Point> = (-n..=n)
        .flat_map(|j| (-n..=n).map(move |i| Point::new(f64::from(i), f64::from(j)) * step))
        .filter(|o| o.length() < reach * radius)
        .collect();
    (0..16)
        .map(|k| {
            // Both ways at once, so that it stays about the middle.
            let away = Point::new(0.5 * share * radius, 0.0)
                .rotated(std::f64::consts::PI * f64::from(k) / 16.0);
            let pairs: Vec<(f64, f64)> = places
                .iter()
                .map(|o| (at(centre + *o + away), at(centre + *o - away)))
                .collect();
            let count = pairs.len() as f64;
            let (a, b) = pairs
                .iter()
                .fold((0.0, 0.0), |s, p| (s.0 + p.0 / count, s.1 + p.1 / count));
            let sum = |f: &dyn Fn(f64, f64) -> f64| -> f64 {
                pairs.iter().map(|p| f(p.0 - a, p.1 - b)).sum::<f64>() / count
            };
            let own =
                (sum(&|a, _| a * a) - noise).max(0.25) * (sum(&|_, b| b * b) - noise).max(0.25);
            sum(&|a, b| a * b) / own.sqrt()
        })
        .fold(-1.0, f64::max)
}

/// Variance of the noise, from second differences along rows (Immerkaer 1996).
fn noise(crop: &Crop) -> f64 {
    let mut all: Vec<f64> = (0..crop.height)
        .flat_map(|j| {
            crop.data[j * crop.width..][..crop.width]
                .windows(3)
                .map(|w| f64::from((w[0] - 2.0 * w[1] + w[2]).abs()))
                .collect::<Vec<_>>()
        })
        .collect();
    all.sort_unstable_by(f64::total_cmp);
    (1.4826 * all[all.len() / 2]).powi(2) / 6.0
}

pub fn streak(image: &Yuv, plane: usize, centre: Point, radius: f64) -> [f64; 8] {
    let region = Region {
        centre,
        half: 2.2 * radius + 8.0,
    };
    let fine = Crop::cut(image, plane, region);
    let calm = fine.halved();
    let loud = noise(&fine);
    [
        moved(&fine, centre, radius, 0.35, 1.0, 0.0),
        moved(&fine, centre, radius, 0.5, 1.0, 0.0),
        moved(&fine, centre, radius, 0.7, 1.0, 0.0),
        moved(&fine, centre, radius, 0.5, 1.3, 0.0),
        moved(&calm, centre, radius, 0.5, 1.0, 0.0),
        moved(&calm, centre, radius, 0.5, 1.3, 0.0),
        moved(&fine, centre, radius, 0.5, 1.0, 0.44 * loud),
        loud.sqrt(),
    ]
}

pub fn told() -> String {
    STREAK.get().map(|v| format!("{v:.4}")).join("|")
}
