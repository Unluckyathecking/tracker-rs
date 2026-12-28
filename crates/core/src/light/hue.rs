//! Whether a line can have the wavelength that somebody gave it, going by its colour.

use super::colour::Light;

/// A colour that the camera shows clearly, and the wavelengths that can look like it. The
/// limits are wide, as cameras differ: only what is plainly wrong should stand out.
struct Hue {
    name: &'static str,
    /// Nanometres.
    from: f64,
    to: f64,
}

const RED: Hue = Hue {
    name: "red",
    from: 570.0,
    to: f64::INFINITY,
};
const GREEN: Hue = Hue {
    name: "green",
    from: 475.0,
    to: 600.0,
};
const BLUE: Hue = Hue {
    name: "blue",
    from: 0.0,
    to: 520.0,
};

/// How much stronger than both others a colour has to be.
const CLEAR: f64 = 1.5;
/// Fainter than this, on the scale of 0 to 255, noise and compression make the colour.
const FAINT: f64 = 25.0;

/// The colour that light has, if no light of this wavelength can look like that. `light` is
/// what stands above the background. Says nothing of white, grey, faint or mixed light, so
/// not of an overexposed line or a camera without colours either.
pub fn wrong_colour(light: Light, wavelength: f64) -> Option<&'static str> {
    let Light {
        red, green, blue, ..
    } = light;
    let is_clear = |one: f64, a: f64, b: f64| one > FAINT && one > CLEAR * a.max(b);
    let hue = if is_clear(red, green, blue) {
        RED
    } else if is_clear(green, red, blue) {
        GREEN
    } else if is_clear(blue, red, green) {
        BLUE
    } else {
        return None;
    };
    (!(hue.from..=hue.to).contains(&wavelength)).then_some(hue.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(red: f64, green: f64, blue: f64) -> Light {
        Light {
            red,
            green,
            blue,
            overall: 0.3 * red + 0.6 * green + 0.1 * blue,
        }
    }

    #[test]
    fn only_a_colour_that_is_plainly_wrong_stands_out() {
        // About as cameras show the lines of hydrogen, mercury and sodium.
        for (seen, wavelength) in [
            (light(200.0, 10.0, 20.0), 656.28),
            (light(10.0, 120.0, 200.0), 486.13),
            (light(60.0, 20.0, 180.0), 434.05),
            (light(90.0, 20.0, 160.0), 404.66),
            (light(40.0, 220.0, 30.0), 546.07),
            (light(220.0, 150.0, 20.0), 589.3),
            (light(230.0, 100.0, 10.0), 589.3),
        ] {
            assert_eq!(wrong_colour(seen, wavelength), None, "{wavelength}");
        }
        assert_eq!(wrong_colour(light(200.0, 9.0, 9.0), 434.05), Some("red"));
        assert_eq!(wrong_colour(light(9.0, 9.0, 200.0), 656.28), Some("blue"));
        assert_eq!(wrong_colour(light(9.0, 200.0, 9.0), 656.28), Some("green"));
        // White, faint and black.
        for seen in [
            light(250.0, 250.0, 250.0),
            light(20.0, 2.0, 2.0),
            light(0.0, 0.0, 0.0),
        ] {
            assert_eq!(wrong_colour(seen, 434.05), None);
        }
    }
}
