//! Find where a later knock, such as one at the end of the track, changes how an object moves.

use super::points::Place;
use crate::geom::Point;

/// How many frames of a track come before a sudden change of its velocity.
pub struct Before {
    /// Those that surely do.
    pub surely: usize,
    /// Those that most likely do.
    pub likely: usize,
}

/// Look for such a change in a track, which is counted from the collision. A knock that sends an object back looks much
/// like strong and even slowing down, so it is not enough to see whether a curve fits.
pub fn before_a_knock(track: &[Place]) -> Option<Before> {
    /// Noise alone passes this in about one of 100 tracks.
    const CLEAR: f64 = 13.0;
    /// The knock can as well be in any frame that fits nearly as well as the best one.
    const NEARLY: f64 = 12.0;
    /// As a part of what a click can be off. Points that the program followed drift a little
    /// together, which is no knock, however small their scatter is.
    const LEAST: f64 = 0.5;
    let count = track.len();
    // Two directions, each with a curve and a knock.
    let freedom = (2 * count).checked_sub(8).filter(|freedom| *freedom > 0)? as f64;
    let (first, last) = (track[0].sample.time, track[count - 1].sample.time);
    let times: Vec<f64> = track
        .iter()
        .map(|place| (place.sample.time - first) / (last - first))
        .collect();
    let curve = Curve::through(&times);
    let axis = |pick: fn(&Point) -> f64| -> Vec<f64> {
        let values = track
            .iter()
            .map(|place| pick(&place.sample.position))
            .collect();
        curve.off(values)
    };
    let off = [axis(|p| p.x), axis(|p| p.y)];
    // How much better it fits if the velocity changes in each frame.
    let better: Vec<f64> = (0..count)
        .map(|frame| {
            let bend = times.iter().map(|t| (t - times[frame]).max(0.0)).collect();
            let bend = curve.off(bend);
            let size = dot(&bend, &bend);
            // The first ones and the last bend nothing that the curve does not.
            if size < 1e-12 {
                return 0.0;
            }
            off.iter().map(|off| dot(off, &bend).powi(2) / size).sum()
        })
        .collect();
    let most = better.iter().copied().fold(0.0, f64::max);
    let whole: f64 = off.iter().map(|off| dot(off, off)).sum();
    let click = track.iter().map(|place| place.click).fold(0.0, f64::max);
    let least = (LEAST * click).powi(2);
    let noise = ((whole - most) / freedom).max(least);
    // From few frames the noise is not known well.
    let clear = CLEAR * (1.0 + 8.0 / freedom);
    if noise.is_nan() || noise <= 0.0 || most <= clear * noise {
        return None;
    }
    let from = |off: f64| better.iter().position(|better| most - better <= off);
    Some(Before {
        surely: from(NEARLY * noise)?,
        likely: from(0.0)?,
    })
}

/// 1, t and t² as columns at right angles to each other, each with the length 1.
struct Curve([Vec<f64>; 3]);

impl Curve {
    fn through(times: &[f64]) -> Self {
        let mut curve = Self([Vec::new(), Vec::new(), Vec::new()]);
        for power in 0..3 {
            let column = times.iter().map(|t| t.powi(power as i32)).collect();
            let column = curve.off(column);
            let length = dot(&column, &column).sqrt();
            curve.0[power] = column.iter().map(|value| value / length).collect();
        }
        curve
    }

    /// What is left of these values without the curve that fits best.
    fn off(&self, mut values: Vec<f64>) -> Vec<f64> {
        for column in self.0.iter().filter(|column| !column.is_empty()) {
            let part = dot(column, &values);
            for (value, unit) in values.iter_mut().zip(column) {
                *value -= part * unit;
            }
        }
        values
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
