//! Text in a drawing: how wide it is, where it wraps, and how equations look.

use crate::table::superscript;

/// About how wide text is, in the wide font that pictures use. Other fonts are
/// narrower, so whatever is given this much room fits.
pub(super) fn width(text: &str, size: f64) -> f64 {
    let widths = text.chars().map(|c| match c {
        ' ' | '.' | ',' | ';' | ':' | '\'' | '|' | '!' | 'i' | 'j' | 'l' => 0.34,
        '(' | ')' | '/' | '-' | 'f' | 'r' | 't' => 0.42,
        '⁰'..='⁾' | '²' | '³' | '¹' | '₀'..='₉' => 0.41,
        'm' | 'M' | 'W' | '%' | '@' => 0.99,
        'w' | '±' | '×' | '=' | '−' | '+' | '<' | '>' => 0.84,
        'A'..='Z' => 0.76,
        c if c.is_ascii() => 0.64,
        // Letters of some languages are as wide as they are tall.
        '\u{2e80}'.. => 1.0,
        _ => 0.8,
    });
    size * widths.sum::<f64>()
}

/// The size at which text fits in `room`, at most `size`.
pub(super) fn fitted(text: &str, size: f64, room: f64) -> f64 {
    size * (room / width(text, size).max(room))
}

/// Put pieces on as few lines as will hold them, `gap` apart.
pub(super) fn wrapped(pieces: &[f64], gap: f64, room: f64) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut used = f64::INFINITY;
    for (index, piece) in pieces.iter().enumerate() {
        if used + gap + piece > room {
            lines.push(Vec::new());
            used = -gap;
        }
        used += gap + piece;
        if let Some(line) = lines.last_mut() {
            line.push(index);
        }
    }
    lines
}

/// Split a long title between words.
pub(super) fn paragraph(text: &str, size: f64, room: f64) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let widths: Vec<f64> = words.iter().map(|w| width(w, size)).collect();
    let line = |line: &Vec<usize>| {
        let words: Vec<&str> = line.iter().map(|&i| words[i]).collect();
        words.join(" ")
    };
    wrapped(&widths, width(" ", size), room)
        .iter()
        .map(line)
        .collect()
}

/// An equation as it is printed: `x0 + v t^2 - 2 pi` becomes `x₀ + v t² − 2 π`.
pub(in crate::export) fn equation(typed: &str) -> String {
    let mut text = String::new();
    let mut rest = typed;
    while let Some(first) = rest.chars().next() {
        let alike = |c: char| c.is_ascii_alphabetic() == first.is_ascii_alphabetic();
        let end = rest.find(|c| !alike(c)).unwrap_or(rest.len());
        let (piece, after) = rest.split_at(end);
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if first.is_ascii_alphabetic() {
            text += match piece {
                "pi" => "π",
                "tau" => "τ",
                other => other,
            };
            // Digits straight after a letter number it, as in `x0`.
            text.extend(after[..digits].chars().map(subscript));
            rest = &after[digits..];
        } else {
            text += &with_powers(piece);
            rest = after;
        }
    }
    text
}

fn with_powers(piece: &str) -> String {
    let mut parts = piece.split('^');
    let mut text = parts.next().unwrap_or_default().replace('-', "−");
    for part in parts {
        let digits = part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        text += &match part[..digits].parse() {
            Ok(power) => superscript(power),
            Err(_) => "^".to_owned(),
        };
        text += &part[digits..].replace('-', "−");
    }
    text
}

fn subscript(digit: char) -> char {
    let number = digit.to_digit(10).unwrap_or(0);
    char::from_u32('₀' as u32 + number).unwrap_or(digit)
}

/// Text that is safe inside SVG.
pub(super) fn escaped(text: &str) -> String {
    let mut safe = String::new();
    for c in text.chars() {
        match c {
            '&' => safe += "&amp;",
            '<' => safe += "&lt;",
            '>' => safe += "&gt;",
            '"' => safe += "&quot;",
            // XML has no way to hold these.
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => safe.push(' '),
            c => safe.push(c),
        }
    }
    safe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equations_are_printed_as_in_a_book() {
        let cases = [
            ("x0 + v0 t + a t^2 / 2", "x₀ + v₀ t + a t² / 2"),
            (
                "c + A exp(-t / tau) sin(2 pi t / T + p)",
                "c + A exp(−t / τ) sin(2 π t / T + p)",
            ),
            ("y = 3 x - 4", "y = 3 x − 4"),
            ("2^x + x^12", "2^x + x¹²"),
            ("λ² ^", "λ² ^"),
        ];
        for (typed, printed) in cases {
            assert_eq!(equation(typed), printed);
        }
    }

    #[test]
    fn long_text_is_split_between_words() {
        let title = "A ball thrown upwards in the hall on a Tuesday";
        let lines = paragraph(title, 20.0, 200.0);
        assert!(lines.len() > 1 && lines.iter().all(|l| width(l, 20.0) <= 200.0));
        assert_eq!(lines.join(" "), title);
        assert_eq!(paragraph("", 20.0, 200.0), Vec::<String>::new());
        assert!((width("wide", fitted("wide", 20.0, 10.0)) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn markup_in_text_stays_text() {
        assert_eq!(escaped("a<b & \"c\"\u{0}"), "a&lt;b &amp; &quot;c&quot; ");
    }
}
