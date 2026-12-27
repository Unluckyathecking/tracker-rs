//! The average of a few runs, and how sure it is.

use crate::geom::{Measured, small_sample_widening};

/// Standard uncertainties, widened for how few runs there are. 1.96 of them make a 95 %
/// interval only if the uncertainties of the runs are right and there are no other errors.
/// Real runs can break both, so nobody is told that it is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Average {
    pub mean: f64,
    /// What differs from run to run. More runs make it smaller.
    pub random: f64,
    /// From placing the line along the known length. More runs do not help.
    pub scale: f64,
    /// Whether the runs agree better than their own uncertainties allow, so that
    /// `random` is from those and not from the spread.
    pub is_from_runs: bool,
}

impl Average {
    pub fn sigma(&self) -> f64 {
        self.random.hypot(self.scale)
    }
}

/// Every run counts the same. `None` for fewer than two.
///
/// The uncertainties of `numbers` leave out what the runs share, such as the error of the known
/// length. `scale_error` is the fraction of the average that the known length may put it out by.
/// It is counted in full, however many runs there are. If each run has a line drawn
/// afresh, the spread has this error in it too, and the interval is a little wide. But a
/// line that was only nudged keeps most of its old error, which no spread can show.
pub fn average(numbers: &[Measured], scale_error: f64) -> Option<Average> {
    let count = numbers.len();
    if count < 2 {
        return None;
    }
    let n = count as f64;
    let mean = numbers.iter().map(|number| number.value / n).sum::<f64>();
    let off = |number: &Measured| (number.value - mean).powi(2);
    let spread = (numbers.iter().map(off).sum::<f64>() / (n - 1.0)).sqrt();
    let from_spread = spread / n.sqrt() * small_sample_widening(count - 1);
    // Two runs can agree by luck. That makes neither of them any surer.
    let from_runs = numbers.iter().map(|n| n.sigma.powi(2)).sum::<f64>().sqrt() / n;
    let average = Average {
        mean,
        random: from_spread.max(from_runs),
        scale: (mean * scale_error).abs(),
        is_from_runs: from_runs > from_spread,
    };
    // Numbers in a file can be too large to square.
    average.sigma().is_finite().then_some(average)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(values: &[f64], sigma: f64) -> Vec<Measured> {
        let number = |value: &f64| Measured::new(*value, sigma);
        values.iter().map(number).collect()
    }

    /// By hand: the mean of 9, 10 and 11 is 10, their spread is 1, and Student's t with
    /// 2 to spare is 4.303.
    #[test]
    fn the_spread_of_few_runs_gives_a_wide_interval() {
        let found = average(&numbers(&[9.0, 10.0, 11.0], 0.01), 0.0).unwrap();
        assert!((found.mean - 10.0).abs() < 1e-12);
        let half = 1.96 * found.sigma();
        assert!((half - 4.303 / 3f64.sqrt()).abs() < 0.002, "{half}");
        assert!(!found.is_from_runs);
        // Two runs say very little: 12.706 times 0.5.
        let two = average(&numbers(&[9.5, 10.5], 0.01), 0.0).unwrap();
        assert!((1.96 * two.sigma() - 12.706 * 0.5).abs() < 0.01);
    }

    /// The error of a length that the runs share is as large in the average as in each.
    #[test]
    fn more_runs_do_not_shrink_the_error_of_the_known_length() {
        let values: Vec<f64> = (0..32).map(|k| [9.7, 9.9][k % 2]).collect();
        let few = average(&numbers(&values[..2], 0.05), 0.02).unwrap();
        let many = average(&numbers(&values, 0.05), 0.02).unwrap();
        assert!((few.scale - 0.02 * 9.8).abs() < 1e-12);
        assert!((many.scale - few.scale).abs() < 1e-12);
        assert!(many.random < 0.1 * few.random);
        assert!(many.sigma() >= many.scale);
    }

    #[test]
    fn runs_that_agree_by_luck_are_no_surer_than_they_were() {
        let found = average(&numbers(&[9.8, 9.8], 0.3), 0.0).unwrap();
        assert!((found.random - 0.3 / 2f64.sqrt()).abs() < 1e-12);
        assert!(found.is_from_runs);
    }

    #[test]
    fn one_run_has_no_average_and_nor_do_impossible_numbers() {
        assert_eq!(average(&numbers(&[9.8], 0.1), 0.0), None);
        assert_eq!(average(&[], 0.0), None);
        assert_eq!(average(&numbers(&[1e300, -1e300], 0.1), 0.0), None);
    }

    /// Runs with a shared error of the length and one of their own, many times over. This
    /// checks the sums here and not the numbers that go into them, which can be further out
    /// than they say.
    #[test]
    fn the_interval_is_wide_enough_for_the_errors_that_it_counts() {
        let mut noise = Noise(7);
        for count in [2, 3, 5, 10] {
            let tries = 4000;
            let inside = (0..tries).filter(|_| {
                let shared = 1.0 + 0.01 * noise.next();
                let run = |_| (9.81 + 0.2 * noise.next()) * shared;
                let values: Vec<f64> = (0..count).map(run).collect();
                let found = average(&numbers(&values, 0.02), 0.01).unwrap();
                (found.mean - 9.81).abs() <= 1.96 * found.sigma()
            });
            let part = inside.count() as f64 / f64::from(tries);
            assert!((0.935..=0.985).contains(&part), "{count} runs: {part}");
        }
    }

    /// Errors as real ones are spread, the same in every test.
    struct Noise(u64);

    impl Noise {
        fn even(&mut self) -> f64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        }

        fn next(&mut self) -> f64 {
            (0..12).map(|_| self.even()).sum::<f64>() - 6.0
        }
    }
}
