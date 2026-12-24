//! Filters that change each value by itself, whatever its place or time.

use super::{Greys, Step};
use crate::image::Yuv;
use std::array;
use std::sync::Arc;

/// The new value for each old one.
pub(super) struct Lookup {
    brightness: [u8; 256],
    colour: [u8; 256],
    /// Whether a new brightness would go past full black or white.
    cut: [bool; 256],
    caution: Option<&'static str>,
}

const CUT: &str = "The filters up to here turn parts of the picture fully black or white. Where that happens at the edge of an object, its centre can move. Use less brightness or contrast.";
const FEW: &str = "The filters up to here leave so little contrast that only a few greys are left, which makes positions less exact. Use more contrast.";
/// With this many greys from black to white, rounding moved the centre of a faint
/// ball on a pattern by 0.05 of a pixel.
const FEWEST: u8 = 20;

impl Lookup {
    /// `caution` is for what these settings do to any picture. Cutting off and
    /// squeezing together are seen to here.
    pub fn new(
        brightness: impl Fn(f64) -> f64,
        colour: impl Fn(f64) -> f64,
        caution: Option<&'static str>,
    ) -> Self {
        let new = |old: usize| brightness(old as f64).round();
        let limit = |new: f64| new.clamp(0.0, 255.0) as u8;
        Self {
            brightness: array::from_fn(|old| limit(new(old))),
            colour: array::from_fn(|old| limit(colour(old as f64).round())),
            cut: array::from_fn(|old| !(0.0..=255.0).contains(&new(old))),
            caution,
        }
    }
}

impl Step for Lookup {
    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let (old, width, _) = from[0].plane(plane);
        let table = if plane == 0 {
            &self.brightness
        } else {
            &self.colour
        };
        for (new, old) in rows.iter_mut().zip(&old[top * width..]) {
            *new = table[usize::from(*old)];
        }
    }

    fn greys(&self, old: Greys) -> Greys {
        let new = old.all().map(|v| self.brightness[usize::from(v)]);
        Greys {
            low: new.clone().min().unwrap_or(old.low),
            high: new.max().unwrap_or(old.high),
        }
    }

    fn caution(&self, old: Greys) -> Option<&'static str> {
        let new = self.greys(old);
        if old.all().any(|v| self.cut[usize::from(v)]) {
            Some(CUT)
        } else if new.high - new.low < FEWEST {
            Some(FEW)
        } else {
            self.caution
        }
    }
}
