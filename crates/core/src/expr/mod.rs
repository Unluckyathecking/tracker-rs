//! Formulas typed by a person: `v0*t + 0.5*a*t^2`, `2x`, `sqrt(vx^2 + vy^2)`.
//!
//! The rules, where people or programs differ:
//! - Angles are in radians. For degrees write `sin(angle*pi/180)`.
//! - `log` is to base 10 and `ln` to base e.
//! - Powers come before a minus sign, so `-x^2` is `-(x^2)`, as on paper but not
//!   in a spreadsheet. They group from the right: `2^3^2` is `2^9`.
//! - `2x`, `2(x + 1)` and `a t` multiply. Where that could be read two ways, as
//!   in `1/2x` or `e^2x`, the formula is refused and brackets are asked for.
//! - `x > 1` is 1 when true and 0 when not. `if(test, yes, no)` picks a value.
//! - Capitals matter in names, so `t` and `T` differ. `pi` and `e` are known
//!   unless the caller has something of that name.
//!
//! Formulas may come from files, so their length and nesting are limited. Both
//! reading and working one out take time in proportion to its length.

mod lex;
mod parse;
mod steps;

use lex::{Token, lex};
use steps::Op;
use thiserror::Error;

/// Longest formula in characters.
pub const MAX_LENGTH: usize = 1000;
/// Deepest nesting of brackets, powers and functions.
pub const MAX_NESTING: usize = 50;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{message} (character {})", .at + 1)]
pub struct ExprError {
    /// The character at fault, counted from 0. One past the end when something
    /// is missing there.
    pub at: usize,
    pub message: String,
}

impl ExprError {
    fn new(at: usize, message: impl Into<String>) -> Self {
        let message = message.into();
        Self { at, message }
    }
}

/// A formula ready to be worked out many times.
#[derive(Clone, Debug)]
pub struct Expr {
    /// Steps for a stack machine, so that nothing here needs recursion.
    steps: Vec<Op>,
    names: usize,
}

impl Expr {
    /// Read a formula that may use the given names.
    pub fn parse<S: AsRef<str>>(text: &str, names: &[S]) -> Result<Self, ExprError> {
        let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        let steps = parse::parse(lex(text, &names)?, &names)?;
        Ok(Self {
            steps,
            names: names.len(),
        })
    }

    /// The value, given one number for each name in the order used to parse.
    ///
    /// Not finite where the formula has no value, as for `1/0` or `sqrt(-1)`, or
    /// where a number was not supplied.
    pub fn eval(&self, values: &[f64]) -> f64 {
        steps::value(&self.steps, values)
    }

    /// How fast the value changes with each name: exact partial derivatives.
    ///
    /// NaN where there is none, as for `abs(x)` at 0. A jump in a comparison or
    /// an `if` is not seen; the slope is that of the part in use.
    pub fn slopes(&self, values: &[f64]) -> Vec<f64> {
        steps::slopes(&self.steps, values, self.names)
    }

    /// Whether the formula mentions the name with this index.
    pub fn uses(&self, name: usize) -> bool {
        self.steps
            .iter()
            .any(|op| matches!(op, Op::Name(k) if *k == name))
    }
}

/// Names in a formula that are not known, functions or constants, in the order
/// they appear. For a curve these are the parameters to find.
pub fn unknown_names<S: AsRef<str>>(text: &str, known: &[S]) -> Result<Vec<String>, ExprError> {
    let known: Vec<&str> = known.iter().map(AsRef::as_ref).collect();
    let mut found: Vec<String> = Vec::new();
    for piece in lex(text, &known)? {
        if let Token::Word(word) = piece.token
            && !known.contains(&word)
            && !parse::is_built_in(word)
            && !found.iter().any(|f| f == word)
        {
            found.push(word.to_owned());
        }
    }
    Ok(found)
}
