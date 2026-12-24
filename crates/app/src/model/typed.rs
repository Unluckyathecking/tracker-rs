//! Reading numbers, angles and distances the way people type them.

use super::length::is_ambiguous;

/// Units that a typed distance can be turned into one another, in metres.
const UNITS: [(&str, f64); 3] = [("m", 1.0), ("cm", 0.01), ("mm", 0.001)];

/// A number with a point or a comma, and with either kind of minus sign. `None` if it
/// is not one.
fn number(text: &str) -> Result<Option<f64>, String> {
    let text = text.trim().replace(['−', '–'], "-");
    let digits = text.trim_start_matches(['-', '+']);
    if is_ambiguous(digits) {
        let (without, point) = (digits.replace(',', ""), digits.replace(',', "."));
        return Err(format!(
            "{digits} could mean {without} or {point}. Type the one you mean."
        ));
    }
    let number = text.replace(',', ".").parse().ok();
    Ok(number.filter(|number: &f64| number.is_finite()))
}

/// Pixels, as for a place in the picture.
pub fn pixels(text: &str) -> Result<f64, String> {
    let digits = text.trim().trim_end_matches("px");
    number(digits)?.ok_or_else(|| "Type a number of pixels, such as 120 or −40.".into())
}

/// Radians in an angle typed in degrees.
pub fn angle(text: &str) -> Result<f64, String> {
    const LARGEST: f64 = 360.0;
    let mut digits = text.trim();
    for sign in ["°", "degrees", "degree", "deg"] {
        digits = digits.trim_end_matches(sign);
    }
    let degrees = number(digits)?.filter(|degrees| degrees.abs() <= LARGEST);
    let radians = degrees.map(f64::to_radians);
    radians.ok_or_else(|| "Type an angle in degrees, such as 12.5 or −3.".into())
}

/// A distance in `unit`, which can be typed in another unit. Nothing typed is no
/// distance.
pub fn distance(text: &str, unit: &str) -> Result<f64, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(0.0);
    }
    let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    let typed = text[digits.len()..].trim();
    let metres = |name: &str| UNITS.iter().find(|(known, _)| *known == name).map(|u| u.1);
    let times = if typed.is_empty() || typed == unit {
        Some(1.0)
    } else {
        metres(&typed.to_lowercase())
            .zip(metres(unit))
            .map(|(a, b)| a / b)
    };
    let value = number(digits)?
        .zip(times)
        .map(|(value, times)| value * times);
    let found = value.filter(|value| value.is_finite());
    found.ok_or_else(|| format!("Type a distance in {unit}, such as 0.5 or −2."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_are_read_as_people_type_them() {
        for (text, degrees) in [
            ("30", 30.0),
            (" 12,5 ", 12.5),
            ("-3°", -3.0),
            ("−3 °", -3.0),
            ("+0.1 degrees", 0.1),
            ("90 deg", 90.0),
            ("0", 0.0),
        ] {
            let read = angle(text).unwrap().to_degrees();
            assert!((read - degrees).abs() < 1e-12, "{text}: {read}");
        }
        for text in [
            "", "°", "up", "0.2 rad", "nan", "inf", "1e999", "361", "--3",
        ] {
            assert!(angle(text).is_err(), "{text}");
        }
    }

    #[test]
    fn distances_are_turned_into_the_unit_in_use() {
        for (text, unit, expected) in [
            ("0.5", "m", 0.5),
            ("−30 cm", "m", -0.3),
            ("30CM", "m", 0.3),
            ("5 mm", "cm", 0.5),
            ("2 m", "mm", 2000.0),
            ("12", "px", 12.0),
            ("12 px", "px", 12.0),
            ("3 ells", "ells", 3.0),
            ("", "m", 0.0),
            ("0", "m", 0.0),
        ] {
            let read = distance(text, unit).unwrap();
            assert!((read - expected).abs() < 1e-9, "{text}: {read}");
        }
        for (text, unit) in [("5 cm", "px"), ("5 px", "m"), ("m", "m"), ("inf", "m")] {
            assert!(distance(text, unit).is_err(), "{text}");
        }
    }

    #[test]
    fn a_comma_that_could_mean_thousands_is_asked_about() {
        for read in [pixels("−1,250"), distance("1,250 m", "m"), angle("1,250")] {
            let told = "1,250 could mean 1250 or 1.250. Type the one you mean.";
            assert_eq!(read, Err(told.into()));
        }
        assert_eq!(pixels("-0,125"), Ok(-0.125));
        assert_eq!(pixels("-40 px"), Ok(-40.0));
    }
}
