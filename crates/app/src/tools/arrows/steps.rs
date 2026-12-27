//! Lengths that are 1, 2 or 5 times a power of ten, so that an arrow can be read with a
//! ruler.

/// What a length may be. The core keeps no larger number, and far less is ever called for.
pub const RANGE: std::ops::RangeInclusive<f64> = 1e-18..=1e18;

const LAST: i32 = 54;

/// The steps are counted from 1, up and down.
fn step(n: i32) -> f64 {
    let digit = [1, 2, 5][n.rem_euclid(3) as usize];
    // Multiplying would add digits that nobody chose.
    format!("{digit}e{}", n.div_euclid(3))
        .parse()
        .expect("it is a number")
}

/// The last step that is not above this.
fn below(length: f64) -> i32 {
    let near = (3.0 * length.log10()).floor() as i32;
    let is_below = |n: &i32| step(*n) <= length * (1.0 + 1e-9);
    let found = (near - 3..=near + 3).rev().find(is_below);
    found.unwrap_or(near).clamp(-LAST, LAST)
}

/// The nearest round length, in proportion.
pub fn round(length: f64) -> f64 {
    let length = length.clamp(*RANGE.start(), *RANGE.end());
    let n = below(length);
    let next = step((n + 1).min(LAST));
    let is_nearer = next / length < length / step(n);
    if is_nearer { next } else { step(n) }
}

pub fn longer(length: f64) -> f64 {
    step((below(length) + 1).min(LAST))
}

pub fn shorter(length: f64) -> f64 {
    let n = below(length);
    let is_between = step(n) < length * (1.0 - 1e-9);
    step(if is_between { n } else { n - 1 }.max(-LAST))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_go_up_and_down_in_round_steps() {
        let mut length = 0.01;
        for next in [0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0] {
            assert_eq!(shorter(longer(length)), length);
            length = longer(length);
            assert_eq!(length, next);
            assert_eq!(round(length), length);
        }
        // One from a file may be anything.
        assert_eq!((shorter(0.3), longer(0.3)), (0.2, 0.5));
        assert_eq!((round(0.3), round(0.4), round(0.09)), (0.2, 0.5, 0.1));
        assert_eq!((shorter(1e-18), longer(1e18)), (1e-18, 1e18));
        assert_eq!(round(0.0), 1e-18);
        for length in [1e-18, 1e18, 3e-18, 9.9e17] {
            assert!(RANGE.contains(&longer(length)) && RANGE.contains(&shorter(length)));
        }
    }
}
