//! When each frame is shown, in the file's own units.

/// A fraction such as a time base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    pub top: i64,
    pub bottom: i64,
}

impl Ratio {
    pub fn value(self) -> f64 {
        self.top as f64 / self.bottom as f64
    }
}

/// Presentation times in units of the time base, in order, one for each frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Times {
    base: Ratio,
    pts: Vec<i64>,
}

impl Times {
    /// From times in any order. `None` if there are none or the base is not positive.
    pub fn new(base: Ratio, mut pts: Vec<i64>) -> Option<Self> {
        pts.sort_unstable();
        pts.dedup();
        (!pts.is_empty() && base.top > 0 && base.bottom > 0).then_some(Self { base, pts })
    }

    pub fn count(&self) -> usize {
        self.pts.len()
    }

    /// Seconds from the first frame to frame `index`, or to the last one.
    pub fn time(&self, index: usize) -> f64 {
        self.stamp(index.min(self.count() - 1)) - self.stamp(0)
    }

    /// The file's own time of a frame, in seconds.
    pub(super) fn stamp(&self, index: usize) -> f64 {
        self.pts[index] as f64 * self.base.value()
    }

    /// Which frame is shown at one of the file's own times, and the seconds since
    /// the first frame.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn place(&self, stamp: f64) -> (usize, f64) {
        let after = self
            .pts
            .partition_point(|p| (*p as f64 * self.base.value()) < stamp);
        let (before, after) = (after.saturating_sub(1), after.min(self.count() - 1));
        let away = |i: usize| (self.stamp(i) - stamp).abs();
        let nearest = if away(before) < away(after) {
            before
        } else {
            after
        };
        (nearest, stamp - self.stamp(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_put_in_order_and_need_a_frame_and_a_clock() {
        let base = Ratio { top: 1, bottom: 10 };
        // Frames stored out of order, the first before zero, one listed twice.
        let times = Times::new(base, vec![-2, 4, 1, 1, 7]).unwrap();
        assert_eq!(times.count(), 4);
        assert_eq!(times.stamp(0), -0.2);
        assert_eq!(times.place(0.44), (2, 0.64));
        assert_eq!(Times::new(base, Vec::new()), None);
        assert_eq!(Times::new(Ratio { top: 1, bottom: 0 }, vec![0]), None);
    }
}
