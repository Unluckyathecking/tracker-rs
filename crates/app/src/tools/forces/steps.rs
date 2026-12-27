//! Lengths that are 1, 2 or 5 times a power of ten, so that an arrow can be read with a
//! ruler.

/// What a length may be, in pixels.
pub const RANGE: std::ops::RangeInclusive<f64> = 1e-9..=1e12;

const FIRST: i32 = -27;
const LAST: i32 = 36;

/// They are counted from 1, up and down.
fn step(n: i32) -> f64 {
    let n = n.clamp(FIRST, LAST);
    let digit = [1, 2, 5][n.rem_euclid(3) as usize];
    // Multiplying would leave digits that nobody chose.
    let written = format!("{digit}e{}", n.div_euclid(3));
    written.parse().expect("it is a number")
}

/// The first step that is longer than this.
fn above(length: f64) -> i32 {
    let is_above = |n: &i32| step(*n) > length * (1.0 + 1e-9);
    (FIRST..=LAST).find(is_above).unwrap_or(LAST)
}

pub fn longer(length: f64) -> f64 {
    step(above(length))
}

pub fn shorter(length: f64) -> f64 {
    let is_below = |n: &i32| step(*n) < length * (1.0 - 1e-9);
    step((FIRST..=LAST).rev().find(is_below).unwrap_or(FIRST))
}

/// The nearest one, in proportion.
pub fn round(length: f64) -> f64 {
    let (low, high) = (step(above(length) - 1), longer(length));
    if high / length < length / low {
        high
    } else {
        low
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_go_up_and_down_in_round_steps() {
        let mut length = 0.01;
        for next in [0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0] {
            assert_eq!(shorter(longer(length)), length);
            length = longer(length);
            assert_eq!((length, round(length)), (next, next));
        }
        // One from a file may be anything.
        assert_eq!((shorter(0.3), longer(0.3)), (0.2, 0.5));
        assert_eq!((round(0.3), round(0.4), round(45.0)), (0.2, 0.5, 50.0));
        assert_eq!((shorter(1e-9), longer(1e12)), (1e-9, 1e12));
        assert!(RANGE.contains(&round(0.0)) && RANGE.contains(&round(1e300)));
    }
}
