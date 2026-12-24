//! Cut a formula into numbers, words and symbols.

use super::{ExprError, MAX_LENGTH};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Token<'a> {
    Number(f64),
    Word(&'a str),
    /// One of `+ - * / ^ ( ) , < > ≤ ≥ = ≠`, whichever way it was typed.
    Symbol(char),
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    pub token: Token<'a>,
    /// Characters before it in the formula.
    pub at: usize,
    pub after_space: bool,
}

pub fn lex<'a>(text: &'a str, names: &[&str]) -> Result<Vec<Piece<'a>>, ExprError> {
    if text.chars().nth(MAX_LENGTH).is_some() {
        let message = format!("Formulas can be at most {MAX_LENGTH} characters long.");
        return Err(ExprError::new(MAX_LENGTH, message));
    }
    let mut pieces = Vec::new();
    let (mut rest, mut at, mut after_space) = (text, 0, false);
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            (rest, at, after_space) = (&rest[first.len_utf8()..], at + 1, true);
            continue;
        }
        let (token, bytes) = next(rest, names).map_err(|m| ExprError::new(at, m))?;
        pieces.push(Piece {
            token,
            at,
            after_space,
        });
        at += rest[..bytes].chars().count();
        (rest, after_space) = (&rest[bytes..], false);
    }
    pieces.push(Piece {
        token: Token::End,
        at,
        after_space,
    });
    Ok(pieces)
}

/// The token that starts the text, and how many bytes it takes.
fn next<'a>(text: &'a str, names: &[&str]) -> Result<(Token<'a>, usize), String> {
    let starts_number = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    if starts_number(text) || text.strip_prefix('.').is_some_and(starts_number) {
        return number(text, names);
    }
    let word = word(text);
    if !word.is_empty() {
        return Ok((Token::Word(word), word.len()));
    }
    for (typed, symbol) in [
        ("<=", '≤'),
        (">=", '≥'),
        ("==", '='),
        ("!=", '≠'),
        ("**", '^'),
        ("×", '*'),
        ("·", '*'),
        ("÷", '/'),
        // The minus sign proper and the dash that word processors put in.
        ("−", '-'),
        ("–", '-'),
    ] {
        if text.starts_with(typed) {
            return Ok((Token::Symbol(symbol), typed.len()));
        }
    }
    let c = text.chars().next().unwrap_or(' ');
    match c {
        '+' | '-' | '*' | '/' | '^' | '(' | ')' | ',' | '<' | '>' | '≤' | '≥' | '≠' => {
            Ok((Token::Symbol(c), c.len_utf8()))
        }
        '=' => Err(
            "Type only what comes after the = sign. To ask whether two things are equal, use ==."
                .into(),
        ),
        '²' | '³' => Err("Write powers with ^, as in x^2.".into()),
        '|' => Err("For the size of something write abs(x).".into()),
        '[' | ']' | '{' | '}' => Err("Use round brackets: ( and ).".into()),
        _ => Err(format!("{c:?} has no meaning here.")),
    }
}

fn word(text: &str) -> &str {
    let part = |c: char| c.is_alphabetic() || c == '_';
    if !text.starts_with(part) {
        return "";
    }
    let end = text.find(|c: char| !part(c) && !c.is_ascii_digit());
    &text[..end.unwrap_or(text.len())]
}

fn number<'a>(text: &'a str, names: &[&str]) -> Result<(Token<'a>, usize), String> {
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let mut end = digits(text);
    if text[end..].starts_with('.') {
        end += 1 + digits(&text[end + 1..]);
        if text[end..].starts_with('.') {
            return Err("This number has two decimal points.".into());
        }
    }
    if let Some(power) = text[end..].strip_prefix(['e', 'E']) {
        let sign = usize::from(power.starts_with(['+', '-']));
        let count = digits(&power[sign..]);
        if count > 0 {
            let name = word(&text[end..]);
            if names.contains(&name) {
                return Err(format!(
                    "This could be a number or a multiple of {name}. Put * before {name}."
                ));
            }
            end += 1 + sign + count;
        }
    }
    match text[..end].parse::<f64>() {
        Ok(value) if value.is_finite() => Ok((Token::Number(value), end)),
        _ => Err("This number is too large.".into()),
    }
}
