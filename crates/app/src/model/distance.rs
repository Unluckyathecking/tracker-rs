//! Reading a distance from the camera the way people type it.

use super::length::Unit;
use tracker_core::analysis::FARTHEST;

/// Metres, where 0 is a distance that is not known. Or what to type instead.
pub fn read_distance(text: &str) -> Result<f64, String> {
    let text = text.trim();
    if matches!(text, "" | "?") {
        return Ok(0.0);
    }
    let (far, unit) = Unit::Metres.read(text)?;
    let metres = unit.turn(far, Unit::Metres);
    let metres = metres.filter(|far| *far <= FARTHEST);
    metres.ok_or_else(|| "Type a distance of no more than 10 km, such as 2.5 m.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_read_as_people_type_them() {
        for (text, metres) in [
            ("2.5", 2.5),
            ("2,5", 2.5),
            ("250 cm", 2.5),
            ("2505mm", 2.505),
            (" 10000 m ", FARTHEST),
            ("?", 0.0),
            ("", 0.0),
        ] {
            assert_eq!(read_distance(text), Ok(metres), "{text}");
        }
        for text in ["far", "-2", "0", "2 feet", "2,500", "10001"] {
            assert!(read_distance(text).is_err(), "{text}");
        }
    }
}
