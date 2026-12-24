//! Find the names in a formula that are still to be given a value.

use super::lex::{Token, lex};
use super::steps::FUNCTIONS;
use super::{ExprError, parse};

/// Names in a formula that are not known, functions or constants, in the order
/// they appear. For a curve these are the parameters to find.
///
/// Any slip of the hand would make one more parameter, and the fit would then
/// quietly answer another question. So names that look like slips are refused:
/// `at` where `t` is known, `log10(t)` and `k(t - 1)`. So is `e`, except in a
/// power such as `e^(-k*t)`, since it is 2.718 and not a parameter.
pub fn unknown_names<S: AsRef<str>>(text: &str, known: &[S]) -> Result<Vec<String>, ExprError> {
    let known: Vec<&str> = known.iter().map(AsRef::as_ref).collect();
    let pieces = lex(text, &known)?;
    let mut found: Vec<String> = Vec::new();
    for (piece, next) in pieces.iter().zip(pieces.iter().skip(1)) {
        let Token::Word(word) = piece.token else {
            continue;
        };
        if known.contains(&word) {
            continue;
        }
        if word == "e" && next.token != Token::Symbol('^') {
            return Err(ExprError::new(piece.at, E));
        }
        if parse::is_built_in(word) {
            continue;
        }
        let called = next.token == Token::Symbol('(');
        if let Some(problem) = slip(word, called, &known) {
            return Err(ExprError::new(piece.at, problem));
        }
        if !found.iter().any(|f| f == word) {
            found.push(word.to_owned());
        }
    }
    Ok(found)
}

const E: &str =
    "Here e is 2.718, for powers such as e^(-k*t). Use another letter for a number to be found.";

/// What is wrong with a name that was probably not meant as one.
fn slip(word: &str, called: bool, known: &[&str]) -> Option<String> {
    let shown: String = word.chars().take(30).collect();
    if called {
        let advice = match (function_at_end(word), function_at_start(word)) {
            (Some((before, name)), _) if before.len() < 30 => {
                format!("To multiply, write {before}*{name}(...).")
            }
            (_, Some(name)) => format!("Did you mean {name}(...)?"),
            _ => format!("To multiply, write {shown}*(...)."),
        };
        return Some(format!("There is no function called {shown}. {advice}"));
    }
    known.iter().find_map(|name| {
        let before: String = word.strip_suffix(name)?.chars().take(30).collect();
        Some(format!(
            "To multiply, write {before}*{name}. A number to be found needs a name that does not end in {name}."
        ))
    })
}

/// Cut `Aexp` into `A` and `exp`.
fn function_at_end(word: &str) -> Option<(&str, &'static str)> {
    let cut = |name: &'static str| {
        let (before, end) = word.split_at_checked(word.len().checked_sub(name.len())?)?;
        end.eq_ignore_ascii_case(name).then_some((before, name))
    };
    let cuts = FUNCTIONS.iter().filter_map(|f| cut(f.name));
    cuts.min_by_key(|(before, _)| before.len())
}

fn function_at_start(word: &str) -> Option<&'static str> {
    let names = FUNCTIONS.iter().map(|f| f.name);
    names
        .filter(|name| word.starts_with(name))
        .max_by_key(|name| name.len())
}
