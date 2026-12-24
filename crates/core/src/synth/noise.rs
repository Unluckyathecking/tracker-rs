//! Camera noise that can be repeated, and a quick way to add it to a picture.

use std::f64::consts::TAU;
use std::sync::LazyLock;

/// Small repeatable random source (SplitMix64, Steele and others 2014).
#[derive(Clone, Debug)]
pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Even over `[0, 1)`.
    pub fn uniform(&mut self) -> f64 {
        even(self.next())
    }

    /// Mean 0, standard deviation 1.
    pub fn gaussian(&mut self) -> f64 {
        let (a, b) = (self.uniform(), self.uniform());
        gaussian(a, b)
    }
}

/// Even over `[0, 1)`, from a random whole number.
fn even(random: u64) -> f64 {
    (random >> 11) as f64 / (1u64 << 53) as f64
}

/// From two numbers even over `[0, 1)` (Box and Muller 1958).
fn gaussian(a: f64, b: f64) -> f64 {
    radius(a) * (TAU * b).cos()
}

fn radius(a: f64) -> f64 {
    (-2.0 * (1.0 - a).ln()).sqrt()
}

/// A brightness as a picture stores it.
fn stored(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// Adds noise to a picture, one value after another.
///
/// Most of the time to draw a picture would go on logarithms and cosines, only for
/// the answer to be rounded to a whole number. So work each out roughly, and
/// exactly only if that could round another way.
pub struct Grain {
    noise: Noise,
    strength: f64,
    /// Most that a rough value can be out by.
    error: f64,
    tables: &'static Tables,
}

impl Grain {
    pub fn new(seed: u64, strength: f64) -> Self {
        Self {
            noise: Noise::new(seed),
            strength,
            error: strength * Tables::ERROR,
            tables: &TABLES,
        }
    }

    /// The value with noise added, as a picture stores it.
    #[inline]
    pub fn add(&mut self, value: f64) -> u8 {
        if self.strength <= 0.0 {
            return rounded(value, 0.0).unwrap_or_else(|| stored(value));
        }
        let (a, b) = (self.noise.next(), self.noise.next());
        let rough = value + self.strength * self.tables.gaussian(a, b);
        rounded(rough, self.error)
            .unwrap_or_else(|| stored(value + self.strength * gaussian(even(a), even(b))))
    }
}

/// How a picture stores anything within `error` of this value. `None` if that is not
/// certain, as when it is not a number.
#[inline]
fn rounded(rough: f64, error: f64) -> Option<u8> {
    /// Far more than the arithmetic itself can lose.
    const SLIP: f64 = 1e-9;
    let margin = error + SLIP;
    let raised = rough + 0.5;
    let whole = raised as u8;
    let part = raised - f64::from(whole);
    (part > margin && part < 1.0 - margin).then_some(whole)
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| Tables {
    radii: steps(|a| {
        let steep = !(Tables::EDGE..=1.0 - Tables::EDGE).contains(&a);
        if steep { f64::NAN } else { radius(a) }
    }),
    cosines: steps(|b| (TAU * b).cos()),
});

/// Both parts of [`gaussian`] in even steps from 0 to 1: the value at the start of
/// each, and how much it rises to the next.
struct Tables {
    /// Not a number near 0 and near 1, where it is too steep for these steps.
    radii: Box<[(f64, f64); STEPS]>,
    cosines: Box<[(f64, f64); STEPS]>,
}

const STEPS: usize = 1024;

fn steps(value: impl Fn(f64) -> f64) -> Box<[(f64, f64); STEPS]> {
    let value = |k: usize| value(k as f64 / STEPS as f64);
    Box::new(std::array::from_fn(|k| (value(k), value(k + 1) - value(k))))
}

impl Tables {
    const EDGE: f64 = 1.0 / 64.0;

    /// Most that [`gaussian`](Self::gaussian) can be out by. Between two steps the
    /// radius is within 1.6e-4, and the cosine within 5e-6, times a radius below 3.
    const ERROR: f64 = 2e-4;

    /// Nearly what the function of the same name gives for these two random numbers,
    /// or not a number.
    #[inline]
    fn gaussian(&self, a: u64, b: u64) -> f64 {
        between(&self.radii, a) * between(&self.cosines, b)
    }
}

/// On the straight line across the step that a random number falls in.
#[inline]
fn between(steps: &[(f64, f64); STEPS], random: u64) -> f64 {
    const REST: u32 = u64::BITS - STEPS.ilog2();
    let (start, rise) = steps[(random >> REST) as usize];
    // The same bits as `even` uses, but signed, which is quicker to convert.
    let rest = (random & ((1 << REST) - 1)) >> 11;
    start + rise * (rest as i64 as f64 / (1u64 << (REST - 11)) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_has_the_stated_spread_and_repeats() {
        let mut rng = Noise::new(9);
        let draws: Vec<f64> = (0..20_000).map(|_| rng.gaussian()).collect();
        let mean = draws.iter().sum::<f64>() / 20_000.0;
        let var = draws.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / 20_000.0;
        assert!(mean.abs() < 0.03 && (var - 1.0).abs() < 0.04);
        assert_eq!(Noise::new(4).next(), Noise::new(4).next());
    }

    #[test]
    fn rough_noise_is_as_close_as_it_says() {
        // Seven places inside each step, and where it starts.
        let places = 8 * STEPS as u64;
        let place = |k: u64| k * (u64::MAX / places + 1);
        let (mut worst, mut unsure): (f64, u64) = (0.0, 0);
        for a in 0..places {
            for b in (0..places).step_by(61) {
                let rough = TABLES.gaussian(place(a), place(b));
                let off = (rough - gaussian(even(place(a)), even(place(b)))).abs();
                worst = worst.max(off);
                unsure += u64::from(rough.is_nan() && b == 0);
            }
        }
        assert!(worst < Tables::ERROR, "{worst:.1e} out");
        assert!(worst > Tables::ERROR / 4.0, "only {worst:.1e} out");
        assert_eq!(unsure, places / 32);
    }

    #[test]
    fn grain_is_stored_as_exact_noise_would_be() {
        for (seed, strength) in [(1, 0.0), (2, 0.5), (3, 2.0), (4, 5.0), (5, 40.0)] {
            let mut grain = Grain::new(seed, strength);
            let mut noise = Noise::new(seed);
            for k in 0..400_000 {
                // From below black to above white, with many exact halves.
                let value = f64::from(k % 1081) / 4.0 - 5.0;
                let exact = if strength > 0.0 {
                    value + strength * noise.gaussian()
                } else {
                    value
                };
                assert_eq!(grain.add(value), stored(exact), "{value}, {strength}");
            }
        }
    }
}
