//! Units as they are printed: `m/s^2` becomes `m s⁻²`.

/// Negative powers instead of `/`, which already separates symbol from unit in a
/// heading. A unit that is not understood is left as it was typed.
pub fn unit_text(unit: &str) -> String {
    let unit = unit.trim();
    printed(unit).unwrap_or_else(|| unit.to_owned())
}

fn printed(unit: &str) -> Option<String> {
    let mut sides = unit.split('/');
    let above: Option<Vec<String>> = sides
        .next()?
        .split_whitespace()
        .filter(|factor| *factor != "1")
        .map(|factor| power(factor, 1))
        .collect();
    let below: Option<Vec<String>> = sides
        .map(|factor| {
            let factor = factor.trim();
            // In `m/s kg` it is not clear which side `kg` belongs to.
            let simple = factor
                .chars()
                .all(|c| c.is_alphabetic() || c.is_ascii_digit() || matches!(c, '^' | '%' | '°'));
            (simple && !factor.is_empty()).then(|| power(factor, -1))?
        })
        .collect();
    Some([above?, below?].concat().join(" "))
}

/// One factor such as `s^2`, raised to `sign`.
fn power(factor: &str, sign: i32) -> Option<String> {
    let (base, exponent) = factor.split_once('^').unwrap_or((factor, "1"));
    let exponent = exponent.parse::<i32>().ok()?.checked_mul(sign)?;
    if base.is_empty() || (sign < 0 && base.chars().any(|c| c.is_ascii_digit())) {
        return None;
    }
    Some(match exponent {
        1 => base.to_owned(),
        n => format!("{base}{}", superscript(n)),
    })
}

pub(crate) fn superscript(number: i32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    number
        .to_string()
        .chars()
        .map(|c| c.to_digit(10).map_or('⁻', |d| DIGITS[d as usize]))
        .collect()
}
