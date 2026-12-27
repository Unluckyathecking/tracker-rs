//! Names that say what the time was, as phones give them, and do not count pictures.

use super::Sequence;

impl Sequence {
    /// Whether the numbers can only be read as times of day, such as `120058`, and counting
    /// by them would go wrong. From 12:00:59 to 12:01:00 the number goes up by 41.
    ///
    /// Within one minute, and wherever else both ways of reading them agree, there is no
    /// harm. Neither is there in a count, as that has numbers from 60 to 99 too.
    pub fn is_clock(&self) -> bool {
        // Hours, minutes and seconds, maybe after a date, maybe with thousandths.
        let parts = match self.digits {
            Some(6 | 14) => 1,
            Some(9 | 17) => 1000,
            _ => return false,
        };
        let read: Option<Vec<u128>> = self.numbers.iter().map(|n| read(*n, parts)).collect();
        read.is_some_and(|times| !is_in_step(&self.numbers, &times))
    }
}

/// The time since the beginning of the calendar, if this can be one, with every month as
/// long as the longest. It only has to differ from the number.
fn read(number: u64, parts: u64) -> Option<u128> {
    let (whole, part) = (number / parts, number % parts);
    let (day, hour) = (whole / 1_000_000, whole / 10_000 % 100);
    let (minute, second) = (whole / 100 % 100, whole % 100);
    let is_time = hour < 24 && minute < 60 && second < 60;
    let seconds = ((u128::from(day) * 24 + u128::from(hour)) * 60 + u128::from(minute)) * 60
        + u128::from(second);
    is_time.then_some(seconds * u128::from(parts) + u128::from(part))
}

/// Whether the times go up as the numbers do, but for a factor.
fn is_in_step(numbers: &[u64], times: &[u128]) -> bool {
    let after = |i: usize| (u128::from(numbers[i] - numbers[0]), times[i] - times[0]);
    let (number, time) = after(1.min(numbers.len() - 1));
    (1..numbers.len()).all(|i| after(i).0 * time == after(i).1 * number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_clock(names: &[&str]) -> bool {
        Sequence::new(names, 1.0).unwrap().is_clock()
    }

    #[test]
    fn times_of_day_are_told_from_counts() {
        for clock in [
            &[
                "IMG_20240101_120058.jpg",
                "IMG_20240101_120059.jpg",
                "IMG_20240101_120100.jpg",
            ][..],
            &[
                "20240101235959.png",
                "20240101235958.png",
                "20240102000000.png",
            ],
            &["P_115959500.jpg", "P_120000000.jpg", "P_120000500.jpg"],
        ] {
            assert!(is_clock(clock), "{clock:?}");
        }
        for harmless in [
            // Within one minute both are the same.
            &["120001.png", "120002.png", "120005.png"][..],
            &["120060.png", "120061.png", "120100.png"],
            // A simulation that writes every hundredth step.
            &["000000.png", "000100.png", "000200.png", "000400.png"],
            &["58.png", "59.png", "100.png"],
            &["alone.png"],
        ] {
            assert!(!is_clock(harmless), "{harmless:?}");
        }
        let count: Vec<String> = (120_000..120_200).map(|n| format!("{n}.png")).collect();
        assert!(!Sequence::new(&count, 1.0).unwrap().is_clock());
    }
}
