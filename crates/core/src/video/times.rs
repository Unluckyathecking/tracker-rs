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

/// Times as the file lists them, in any order.
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Listed {
    pub base: Ratio,
    pub pts: Vec<i64>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Listed {
    /// Without the pictures at the start of a clip cut from a longer one that need others
    /// left behind. They are stored after the first picture, but shown before it.
    ///
    /// Some shown before it can be decoded all the same. `decoded` is when the first to
    /// come from the decoder is shown, and by which clock. If that is not a time listed,
    /// the file begins between whole pictures, and what is shown before the first picture
    /// listed was made without all it needs.
    ///
    /// If the first picture is damaged it still counts, but any shown before it are left
    /// out without a word, as nothing tells them from those of a cut.
    pub fn starting(self, stored_first: i64, decoded: Option<(i64, Ratio)>) -> Self {
        // In whole ticks, as seconds would lose the last digits of a large count.
        let ticks = |(pts, base): (i64, Ratio)| {
            if base == self.base {
                pts
            } else {
                (pts as f64 * base.value() / self.base.value()).round() as i64
            }
        };
        let decoded = decoded.map(ticks).filter(|pts| self.pts.contains(pts));
        let earliest = decoded.map_or(stored_first, |pts| pts.min(stored_first));
        let shown = self.pts.into_iter().filter(|pts| *pts >= earliest);
        Self {
            base: self.base,
            pts: shown.collect(),
        }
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
    /// the first frame. `None` before that frame, where some decoders put pictures made
    /// without all they need.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn place(&self, stamp: f64) -> Option<(usize, f64)> {
        let half_a_tick = self.base.value() / 2.0;
        if stamp < self.stamp(0) - half_a_tick {
            return None;
        }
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
        Some((nearest, stamp - self.stamp(0)))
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
        assert_eq!(times.place(0.44), Some((2, 0.64)));
        assert_eq!(times.place(-0.24).unwrap().0, 0);
        assert_eq!(times.place(-0.3), None);
        assert_eq!(Times::new(base, Vec::new()), None);
        assert_eq!(Times::new(Ratio { top: 1, bottom: 0 }, vec![0]), None);
    }

    #[test]
    fn a_cut_clip_starts_with_what_can_be_decoded() {
        let clock = |bottom| Ratio { top: 1, bottom };
        // The first picture stored is shown at 8.
        let kept = |decoded, bottom| {
            let (base, pts) = (clock(10), vec![8, 6, 7, 11, 9, 10]);
            let listed = Listed { base, pts };
            listed.starting(8, Some((decoded, clock(bottom)))).pts
        };
        assert_eq!(kept(8, 10), [8, 11, 9, 10]);
        assert_eq!(kept(7, 10), [8, 7, 11, 9, 10]);
        // By a finer clock.
        assert_eq!(kept(69, 100), [8, 7, 11, 9, 10]);
        // The first is damaged, and so is not left out.
        assert_eq!(kept(9, 10), [8, 11, 9, 10]);
        // Decoded without what it needed, from before anything listed.
        assert_eq!(kept(3, 10), [8, 11, 9, 10]);
    }

    #[test]
    fn large_counts_of_ticks_are_exact() {
        // Nanoseconds since 1970, too many for seconds to tell one from the next.
        const NOW: i64 = 1_790_000_000_000_000_001;
        let (top, bottom) = (1, 1_000_000_000);
        let kept = |decoded| {
            let (base, pts) = (Ratio { top, bottom }, vec![NOW, NOW - 2, NOW - 1, NOW + 1]);
            let listed = Listed { base, pts };
            listed.starting(NOW, Some((decoded, base))).pts
        };
        assert_eq!(kept(NOW), [NOW, NOW + 1]);
        assert_eq!(kept(NOW - 1), [NOW, NOW - 1, NOW + 1]);
    }
}
