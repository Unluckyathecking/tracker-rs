//! How far a model is from measured points, beside how sure those are.

use crate::geom::{Measured, Point};

/// Standard uncertainties in the half of a 95 % interval.
const HALF: f64 = 1.96;

/// How often a model that is right may be said to be wrong.
const BY_CHANCE: f64 = 0.05;

/// Fewer points than this don't show their own scatter, so that even their ± is taken on
/// trust.
const FEWEST: usize = 5;

/// A point and where the model is at the same time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    /// As it is shown.
    pub point: [Measured; 2],
    pub model: Point,
    /// The standard uncertainty of how far apart they are. It has the errors of the point
    /// and of what the model starts from, but not what moves both together. Nothing if it is
    /// not known. The point is not judged then, or where it is zero.
    pub sigma: Option<[f64; 2]>,
}

/// Along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Along {
    /// Points whose distance has a ±. One that the model starts from cannot miss.
    pub judged: usize,
    /// Those of them that are no further off than it.
    pub within: usize,
}

/// What the distances say about the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The errors can explain them.
    Explained,
    /// They cannot.
    Beyond,
    /// Many points are off, but none by much. An error that they share does that too.
    Unclear,
    /// There are not enough points with a ±.
    TooFew,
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
    /// The largest distance along an axis, counted in its standard uncertainty.
    pub worst: f64,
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

    /// How far off the model is, counted in the standard uncertainty of that distance.
    /// Nothing without one.
    pub fn in_sigmas(&self) -> [Option<f64>; 2] {
        let off = self.off();
        let sigma = |k: usize| Some(self.sigma?[k]).filter(|sigma| *sigma > 0.0);
        [(0, off.x), (1, off.y)].map(|(k, off)| sigma(k).map(|sigma| off.abs() / sigma))
    }
}

impl Apart {
    /// Errors that the distances share make them miss together, so how many miss says little, and
    /// one bad start can put all of them outside their ±. But the largest of so many
    /// normal errors passes [`limit`] at most once in twenty times, whatever they share.
    /// So only a point that is further off than that speaks against the model.
    ///
    /// If none is, but more miss than separate errors would explain, there is no telling a
    /// shared error from a model that is wrong by a little.
    pub fn verdict(&self) -> Verdict {
        let judged: usize = self.along.iter().map(|along| along.judged).sum();
        let within: usize = self.along.iter().map(|along| along.within).sum();
        if self.along.iter().all(|along| along.judged < FEWEST) {
            return Verdict::TooFew;
        }
        let n = judged as f64;
        // Two standard deviations more than usual.
        let usual = 0.05 * n + 2.0 * (0.05 * 0.95 * n).sqrt();
        if self.worst > limit(judged) {
            Verdict::Beyond
        } else if (judged - within) as f64 <= usual {
            Verdict::Explained
        } else {
            Verdict::Unclear
        }
    }
}

/// What the largest of so many normal errors passes with a chance of at most
/// [`BY_CHANCE`], in standard deviations. The chances of all of them are added up, which is
/// too many if they go together and never too few.
fn limit(count: usize) -> f64 {
    let each = BY_CHANCE / count.max(1) as f64;
    let two_sided = (2.0 / std::f64::consts::PI).sqrt();
    // The tail of a normal curve beyond z is less than its height there over z.
    (0..20).fold(3.0, |z: f64, _| {
        (2.0 * (two_sided / (each * z)).ln()).sqrt()
    })
}

/// Nothing without points.
pub fn apart(pairs: &[Pair]) -> Option<Apart> {
    let distances = || pairs.iter().map(Pair::distance);
    let (farthest, largest) = distances().enumerate().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let squares: f64 = distances().map(|d| d * d).sum();
    let mut along = [Along::default(); 2];
    let mut worst: f64 = 0.0;
    for pair in pairs {
        for (along, off) in along.iter_mut().zip(pair.in_sigmas()) {
            along.judged += usize::from(off.is_some());
            along.within += usize::from(off.is_some_and(|off| off <= HALF));
            worst = worst.max(off.unwrap_or(0.0));
        }
    }
    Some(Apart {
        points: pairs.len(),
        typical: (squares / pairs.len() as f64).sqrt(),
        largest,
        farthest,
        along,
        worst,
    })
}

#[cfg(test)]
mod tests {
    use super::limit;

    #[test]
    fn the_limit_is_that_of_a_normal_curve() {
        // From tables: beyond 2.576 lies 1 %, and beyond 3.291 lies 0.1 %.
        for (count, table) in [(5, 2.576), (50, 3.291)] {
            let found = limit(count);
            assert!((0.0..0.08).contains(&(found - table)), "{count}: {found}");
        }
    }
}
