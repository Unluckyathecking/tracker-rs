//! Numbering frames from the times listed in a file.

use crate::edits::Shown;
use tracker_core::video::{Ratio, Times};

/// The frames of a clip, and which packet of the file holds each.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub times: Times,
    /// For each packet, in the order given, the number of its frame. Packets not
    /// shown are still needed to decode others.
    pub numbers: Vec<Option<usize>>,
}

/// Number the packets whose times are shown. Those at the places in `hidden` only help
/// to decode others. Pictures shown before the first one stored need others that are not
/// in the file, except at the places in `sound`. `None` if there are none to number.
pub fn order(
    base: Ratio,
    ticks: &[i64],
    hidden: &[u32],
    sound: &[u32],
    shown: &Shown,
) -> Option<Order> {
    let first = *ticks.first()?;
    let mut pictures: Vec<bool> = ticks.iter().map(|tick| *tick >= first).collect();
    for (places, picture) in [(sound, true), (hidden, false)] {
        for place in places {
            *pictures.get_mut(*place as usize)? = picture;
        }
    }
    let mut seen: Vec<i64> = ticks
        .iter()
        .zip(&pictures)
        .filter(|(t, picture)| **picture && shown.contains(t))
        .map(|(t, _)| *t)
        .collect();
    seen.sort_unstable();
    seen.dedup();
    let mut taken = vec![false; seen.len()];
    let numbers = ticks
        .iter()
        .zip(&pictures)
        .map(|(tick, picture)| {
            let number = seen.binary_search(tick).ok().filter(|_| *picture)?;
            // Of two pictures at one time only the first counts.
            (!std::mem::replace(&mut taken[number], true)).then_some(number)
        })
        .collect();
    let times = Times::new(base, seen)?;
    Some(Order { times, numbers })
}

/// Ticks a second as a time base. MP4 has a whole number of them, and Matroska a
/// whole number of nanoseconds in each.
pub fn base(resolution: f64) -> Option<Ratio> {
    const NANOSECONDS: f64 = 1e9;
    let whole = |value: f64| ((value - value.round()).abs() < 1e-6).then(|| value.round() as i64);
    if !(1e-3..=1e12).contains(&resolution) {
        return None;
    }
    whole(resolution)
        .map(|bottom| Ratio { top: 1, bottom })
        .or_else(|| {
            let bottom = NANOSECONDS as i64;
            whole(NANOSECONDS / resolution).map(|top| Ratio { top, bottom })
        })
        .filter(|ratio| ratio.top > 0 && ratio.bottom > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::ALL;

    const BASE: Ratio = Ratio { top: 1, bottom: 10 };

    #[test]
    fn frames_are_numbered_in_the_order_shown() {
        // Stored as pictures that need others are, uneven, starting before zero.
        let order = order(BASE, &[-2, 6, 1, 3, 11], &[], &[], &ALL).unwrap();
        assert_eq!(order.numbers, [0, 3, 1, 2, 4].map(Some));
        assert_eq!(order.times.count(), 5);
    }

    #[test]
    fn frames_cut_off_or_repeated_get_no_number() {
        let made = order(BASE, &[-4, 0, -2, 2, 2, 4, 6], &[], &[], &(0..6)).unwrap();
        let numbers = [None, Some(0), None, Some(1), None, Some(2), None];
        assert_eq!(made.numbers, numbers);
        assert_eq!(order(BASE, &[1, 2], &[], &[], &(5..9)), None);
    }

    #[test]
    fn pictures_that_need_others_cut_off_the_file_get_no_number() {
        let made = order(BASE, &[8, 6, 7, 11, 9, 10], &[], &[], &ALL).unwrap();
        let numbers = [Some(0), None, None, Some(3), Some(1), Some(2)];
        assert_eq!(made.numbers, numbers);
        assert_eq!(made.times.count(), 4);
        // Unless the second of them needs nothing that is missing.
        let made = order(BASE, &[8, 6, 7, 11, 9, 10], &[], &[2], &ALL).unwrap();
        let numbers = [Some(1), None, Some(0), Some(4), Some(2), Some(3)];
        assert_eq!(made.numbers, numbers);
    }

    #[test]
    fn hidden_pictures_get_no_number() {
        // The first has the time of the one after it, and the second its own.
        let made = order(BASE, &[0, 2, 2, 4, 5, 6], &[1, 4], &[], &ALL).unwrap();
        let numbers = [Some(0), None, Some(1), Some(2), None, Some(3)];
        assert_eq!(made.numbers, numbers);
        assert_eq!(made.times.count(), 4);
        assert_eq!(order(BASE, &[0, 2], &[0, 1], &[], &ALL), None);
    }

    #[test]
    fn time_bases_are_exact() {
        let is = |resolution, top, bottom| base(resolution) == Some(Ratio { top, bottom });
        assert!(is(15_360.0, 1, 15_360));
        assert!(is(1000.0, 1, 1000));
        // A Matroska clock of 333667 nanoseconds.
        assert!(is(1e9 / 333_667.0, 333_667, 1_000_000_000));
        assert_eq!(base(0.0), None);
        assert_eq!(base(f64::NAN), None);
        assert_eq!(base(1234.567), None);
    }
}
