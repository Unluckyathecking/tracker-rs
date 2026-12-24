//! The pattern of the background: three sine waves added together.

/// How fast each climbs along x and y, and where it starts.
pub const RIPPLES: [(f64, f64, f64); 3] =
    [(0.11, 0.05, 0.3), (-0.04, 0.13, 1.1), (0.29, -0.21, 2.0)];

/// Sines and cosines of the ripples along each edge of a picture. Those at every
/// point follow from `sin(a + b)`, which saves working out a sine for each.
pub struct Ripples {
    across: Vec<[(f64, f64); 3]>,
    down: Vec<[(f64, f64); 3]>,
}

impl Ripples {
    /// For the middles of squares, with so many of them to a pixel each way.
    pub fn new(width: usize, height: usize, squares: usize) -> Self {
        let middle = |k: usize| (k as f64 + 0.5) / squares as f64;
        Self {
            across: (0..width * squares)
                .map(|i| RIPPLES.map(|(fx, _, start)| (fx * middle(i) + start).sin_cos()))
                .collect(),
            down: (0..height * squares)
                .map(|j| RIPPLES.map(|(_, fy, _)| (fy * middle(j)).sin_cos()))
                .collect(),
        }
    }

    /// Their sum at the middle of a square.
    pub fn at(&self, i: usize, j: usize) -> f64 {
        sum(&self.across[i], &self.down[j])
    }

    /// Their sums along a row.
    pub fn fill(&self, j: usize, row: &mut [f64]) {
        for (value, across) in row.iter_mut().zip(&self.across) {
            *value = sum(across, &self.down[j]);
        }
    }
}

#[inline]
fn sum([a, b, c]: &[(f64, f64); 3], [d, e, f]: &[(f64, f64); 3]) -> f64 {
    (a.0 * d.1 + a.1 * d.0) + (b.0 * e.1 + b.1 * e.0) + (c.0 * f.1 + c.1 * f.0)
}
