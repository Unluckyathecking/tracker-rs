//! Whether an object that seems to rest strays further than noise takes it.

use crate::geom::Measured;
use crate::kinematics::State;

/// Movement too slow to show from one point to the next adds up over several, and
/// noise averages out. So this compares the means of short blocks with a steady
/// drift, which a change of place already accounts for.
#[derive(Clone, Copy, Default)]
pub struct Wander {
    chi2: f64,
    freedom: f64,
}

impl Wander {
    pub fn of(states: &[State]) -> Self {
        let axis = |pick: fn(&State) -> Measured| {
            let values: Vec<Measured> = states.iter().map(pick).collect();
            Self::along(&values)
        };
        let mut both = axis(|s| s.position.x);
        both.add(axis(|s| s.position.y));
        both
    }

    fn along(values: &[Measured]) -> Self {
        const BLOCK: usize = 8;
        let blocks = values.len() / BLOCK;
        // Two of them always fit a drift.
        if blocks < 3 {
            return Self::default();
        }
        let n = values.len() as f64;
        let time = |k: usize| k as f64 - (n - 1.0) / 2.0;
        let each = || values.iter().enumerate();
        let mean = values.iter().map(|m| m.value).sum::<f64>() / n;
        let spread: f64 = each().map(|(k, _)| time(k).powi(2)).sum();
        let drift = each().map(|(k, m)| time(k) * (m.value - mean)).sum::<f64>() / spread;
        let rest: Vec<f64> = each()
            .map(|(k, m)| m.value - mean - drift * time(k))
            .collect();
        let block = |(rest, values): (&[f64], &[Measured])| {
            let variance: f64 = values.iter().map(|m| m.sigma.powi(2)).sum();
            rest.iter().sum::<f64>().powi(2) / variance
        };
        let pairs = rest.chunks_exact(BLOCK).zip(values.chunks_exact(BLOCK));
        Self {
            chi2: pairs.map(block).sum(),
            freedom: (blocks - 2) as f64,
        }
    }

    pub fn add(&mut self, other: Self) {
        self.chi2 += other.chi2;
        self.freedom += other.freedom;
    }

    /// Whether there were enough points to judge.
    pub fn is_known(self) -> bool {
        self.freedom > 0.0
    }

    /// Noise alone passes this about once in a hundred times.
    pub fn is_clear(self) -> bool {
        self.chi2 > self.freedom + 3.0 * (2.0 * self.freedom).sqrt()
    }
}
