//! How far a model is from measured points, beside how sure those are.

use crate::geom::{Measured, Point};

/// Standard uncertainties in the half of a 95 % interval.
const HALF: f64 = 1.96;

/// A point and where the model is at the same time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    /// With everything that its uncertainty covers.
    pub point: [Measured; 2],
    pub model: Point,
}

/// Along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Along {
    /// Points that have a ±. One that is the zero itself has none.
    pub judged: usize,
    /// Those of them whose ± reaches the model.
    pub within: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    pub points: usize,
    /// The root of the mean square distance.
    pub typical: f64,
    pub largest: f64,
    /// Which pair is that far apart.
    pub farthest: usize,
    /// Across and up.
    pub along: [Along; 2],
}

impl Pair {
    pub fn distance(&self) -> f64 {
        self.off().length()
    }

    /// The model less the point.
    pub fn off(&self) -> Point {
        let [x, y] = self.point;
        self.model - Point::new(x.value, y.value)
    }

    /// How far off the model is, counted in the ± of the point. Nothing for one that has
    /// no ±.
    pub fn in_halves(&self) -> [Option<f64>; 2] {
        let off = self.off();
        let [x, y] = self.point;
        [(off.x, x), (off.y, y)]
            .map(|(off, m)| (m.sigma > 0.0).then(|| off.abs() / (HALF * m.sigma)))
    }
}

impl Along {
    /// Whether no more points miss the model than would by chance, if it were right. The
    /// ± of a point holds the true place 19 times in 20, so of `n` points about `n / 20`
    /// miss it, and in 98 cases of 100 at most two standard deviations more. Errors that points
    /// share make misses come together, which this does not know.
    pub fn is_explained(&self) -> bool {
        let n = self.judged as f64;
        let missed = (self.judged - self.within) as f64;
        missed <= (0.05 * n + 2.0 * (0.05 * 0.95 * n).sqrt()).max(1.0)
    }
}

impl Apart {
    /// Whether the ± of the points accounts for all that the model is off by.
    pub fn is_explained(&self) -> bool {
        self.along.iter().all(Along::is_explained)
    }
}

/// Nothing without points.
pub fn apart(pairs: &[Pair]) -> Option<Apart> {
    let distances = || pairs.iter().map(Pair::distance);
    let (farthest, largest) = distances().enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let squares: f64 = distances().map(|d| d * d).sum();
    let mut along = [Along::default(); 2];
    for pair in pairs {
        for (along, off) in along.iter_mut().zip(pair.in_halves()) {
            along.judged += usize::from(off.is_some());
            along.within += usize::from(off.is_some_and(|off| off <= 1.0));
        }
    }
    Some(Apart {
        points: pairs.len(),
        typical: (squares / pairs.len() as f64).sqrt(),
        largest,
        farthest,
        along,
    })
}
