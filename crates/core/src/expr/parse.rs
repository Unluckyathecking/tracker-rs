//! Turn the pieces of a formula into steps.
//!
//! Plain recursive descent. Every way of nesting goes through `signed`, which
//! counts the depth, so hostile input cannot use up the stack.

use super::lex::{Piece, Token};
use super::steps::{FUNCTIONS, Function, Op};
use super::{ExprError, MAX_NESTING};
use std::f64::consts::{E, PI};

type Parsed = Result<(), ExprError>;

struct Parser<'a> {
    pieces: Vec<Piece<'a>>,
    next: usize,
    names: &'a [&'a str],
    steps: Vec<Op>,
    depth: usize,
    /// Set while the factor just read ends in a power that could be taken to
    /// swallow whatever follows it.
    loose_power: bool,
}

pub fn parse(pieces: Vec<Piece>, names: &[&str]) -> Result<Vec<Op>, ExprError> {
    let mut parser = Parser {
        pieces,
        next: 0,
        names,
        steps: Vec::new(),
        depth: 0,
        loose_power: false,
    };
    parser.formula()?;
    let left = parser.here();
    match left.token {
        Token::End => Ok(parser.steps),
        Token::Symbol(')') => Err(ExprError::new(left.at, "This bracket was never opened.")),
        Token::Symbol(',') => Err(ExprError::new(left.at, DECIMALS)),
        _ => Err(ExprError::new(
            left.at,
            "Compare only two things at a time.",
        )),
    }
}

const DECIMALS: &str = "Use a point for decimals, as in 1.5.";
const IF: &str = "Write if with three parts: if(test, value when true, value when false).";

fn find_function(word: &str) -> Option<&'static Function> {
    FUNCTIONS.iter().find(|f| f.name.eq_ignore_ascii_case(word))
}

/// The function in `Asin`, which could be `A*sin` or the inverse of `sin`. In
/// `ASIN` the capital says nothing.
fn after_capital_a(word: &str) -> Option<&'static str> {
    let rest = word.strip_prefix('A')?;
    let capitals = rest.chars().all(char::is_uppercase);
    let mut functions = ["sin", "cos", "tan"].into_iter();
    functions.find(|name| !capitals && name.eq_ignore_ascii_case(rest))
}

fn is_if(word: &str) -> bool {
    word.eq_ignore_ascii_case("if")
}

fn constant(word: &str) -> Option<f64> {
    match word {
        "pi" | "Pi" | "PI" | "π" => Some(PI),
        "e" => Some(E),
        _ => None,
    }
}

pub fn is_built_in(word: &str) -> bool {
    is_if(word) || find_function(word).is_some() || constant(word).is_some()
}

impl<'a> Parser<'a> {
    fn here(&self) -> Piece<'a> {
        // The last piece is always `End`, and nothing steps past it.
        self.pieces[self.next.min(self.pieces.len() - 1)]
    }

    /// Step over the symbol if it comes next.
    fn take(&mut self, symbol: char) -> bool {
        let found = self.here().token == Token::Symbol(symbol);
        self.next += usize::from(found);
        found
    }

    fn take_any(&mut self, symbols: &[char]) -> Option<char> {
        symbols.iter().copied().find(|s| self.take(*s))
    }

    fn formula(&mut self) -> Parsed {
        self.sum()?;
        if let Some(sign) = self.take_any(&['<', '>', '≤', '≥', '=', '≠']) {
            self.sum()?;
            self.steps.push(Op::Compare(sign));
        }
        Ok(())
    }

    fn sum(&mut self) -> Parsed {
        self.product()?;
        while let Some(sign) = self.take_any(&['+', '-']) {
            self.product()?;
            self.steps
                .push(if sign == '+' { Op::Add } else { Op::Subtract });
        }
        Ok(())
    }

    fn product(&mut self) -> Parsed {
        self.signed()?;
        let mut divided = false;
        loop {
            if let Some(sign) = self.take_any(&['*', '/']) {
                self.signed()?;
                divided = sign == '/';
                self.steps
                    .push(if divided { Op::Divide } else { Op::Multiply });
            } else if self.multiplies_unsaid(divided)? {
                self.power()?;
                self.steps.push(Op::Multiply);
            } else {
                return Ok(());
            }
        }
    }

    /// Whether a factor follows with no sign, as in `2x`.
    fn multiplies_unsaid(&self, divided: bool) -> Result<bool, ExprError> {
        let here = self.here();
        let problem = match here.token {
            Token::Number(_) => "Something is missing before this number, such as * or +.",
            Token::Word(_) | Token::Symbol('(') if divided => {
                "This could be on the top or the bottom of the fraction. Add brackets to show which."
            }
            Token::Word(_) | Token::Symbol('(') if self.loose_power => {
                "This could be part of the power or not. Add brackets round the power, or a *."
            }
            Token::Word(_) | Token::Symbol('(') => return Ok(true),
            _ => return Ok(false),
        };
        Err(ExprError::new(here.at, problem))
    }

    fn signed(&mut self) -> Parsed {
        let at = self.here().at;
        self.depth += 1;
        if self.depth > MAX_NESTING {
            let message = "Too many brackets or powers inside one another.";
            return Err(ExprError::new(at, message));
        }
        let mut negative = false;
        while let Some(sign) = self.take_any(&['+', '-']) {
            negative ^= sign == '-';
        }
        self.power()?;
        if negative {
            self.steps.push(Op::Negate);
        }
        self.depth -= 1;
        Ok(())
    }

    fn power(&mut self) -> Parsed {
        self.atom()?;
        self.loose_power = false;
        if self.take('^') {
            let start = self.next;
            self.signed()?;
            self.steps.push(Op::Power);
            self.loose_power = !self.stands_apart(start);
        }
        Ok(())
    }

    /// Whether a power that began at `start` clearly ends here: `x^(2)y` and
    /// `x^2 y` do, `x^2y`, `e^k t` and `e^-2 t` do not.
    fn stands_apart(&self, start: usize) -> bool {
        let power = &self.pieces[start..self.next];
        match (power[0].token, power[power.len() - 1].token) {
            (Token::Symbol('('), Token::Symbol(')')) => true,
            (Token::Number(_), _) => power.len() == 1 && self.here().after_space,
            _ => false,
        }
    }

    fn atom(&mut self) -> Parsed {
        let here = self.here();
        match here.token {
            Token::Number(value) => {
                self.next += 1;
                self.steps.push(Op::Number(value));
                Ok(())
            }
            Token::Word(word) => {
                self.next += 1;
                self.word(word, here.at)
            }
            Token::Symbol('(') => {
                self.next += 1;
                self.formula()?;
                self.close(here.at, DECIMALS)
            }
            Token::Symbol(symbol) => {
                let message = format!("Something is missing before {symbol}.");
                Err(ExprError::new(here.at, message))
            }
            Token::End if self.next == 0 => Err(ExprError::new(here.at, "Type a formula.")),
            Token::End => Err(ExprError::new(here.at, "The formula stops too soon.")),
        }
    }

    /// Expect the end of the bracket opened at `open`.
    fn close(&mut self, open: usize, on_comma: &str) -> Parsed {
        if self.take(')') {
            return Ok(());
        }
        let here = self.here();
        Err(match here.token {
            Token::End => ExprError::new(open, "This bracket is never closed."),
            Token::Symbol(',') => ExprError::new(here.at, on_comma),
            _ => ExprError::new(here.at, "Compare only two things at a time."),
        })
    }

    fn word(&mut self, word: &str, at: usize) -> Parsed {
        let open = self.here();
        let called = open.token == Token::Symbol('(');
        let given = self.names.iter().position(|n| *n == word);
        if let Some(name) = after_capital_a(word)
            && (called || given.is_none())
        {
            let message = format!(
                "This could be A times {name} or the inverse of {name}. Write A*{name}(...) or a{name}(...)."
            );
            return Err(ExprError::new(at, message));
        }
        if called && is_if(word) {
            self.next += 1;
            return self.choice(open.at);
        }
        if let (true, Some(function)) = (called, find_function(word)) {
            self.next += 1;
            self.formula()?;
            let on_comma = format!("{} takes one value. {DECIMALS}", function.name);
            self.close(open.at, &on_comma)?;
            self.steps.push(Op::Call(function));
            return Ok(());
        }
        let step = if let Some(k) = given {
            Op::Name(k)
        } else if let Some(value) = constant(word) {
            Op::Number(value)
        } else {
            return Err(ExprError::new(at, self.unknown(word)));
        };
        self.steps.push(step);
        Ok(())
    }

    fn choice(&mut self, open: usize) -> Parsed {
        for part in 0..3 {
            self.formula()?;
            if part < 2 && !self.take(',') {
                return Err(ExprError::new(self.here().at, IF));
            }
        }
        self.close(open, IF)?;
        self.steps.push(Op::Choose);
        Ok(())
    }

    fn unknown(&self, word: &str) -> String {
        if is_if(word) {
            return IF.into();
        }
        if let Some(Function { name, .. }) = find_function(word) {
            return if self.here().token == Token::Symbol('^') {
                format!("Put the power last, as in {name}(x)^2.")
            } else {
                format!("Put brackets after {name}, as in {name}(x).")
            };
        }
        const SHOWN: usize = 30;
        if word.chars().nth(SHOWN).is_some() {
            return "There is nothing with this name.".into();
        }
        let hint = match (self.as_product(word), self.names) {
            (Some(product), _) => format!("To multiply, write {product}."),
            (None, []) => "Only numbers and functions can be used here.".into(),
            (None, names) => {
                let shown: Vec<&str> = names.iter().copied().take(12).collect();
                format!("You can use {}.", shown.join(", "))
            }
        };
        format!("There is nothing called {word}. {hint}")
    }

    /// Read `vt` as `v*t` when both are known, to suggest it.
    fn as_product(&self, word: &str) -> Option<String> {
        // The best reading of everything up to each byte.
        let mut readings: Vec<Option<String>> = vec![None; word.len() + 1];
        readings[0] = Some(String::new());
        let ends = |from: usize| (from + 1..=word.len()).filter(|i| word.is_char_boundary(*i));
        for from in 0..word.len() {
            let Some(before) = readings[from].clone() else {
                continue;
            };
            for to in ends(from) {
                let part = &word[from..to];
                if self.names.contains(&part) || constant(part).is_some() {
                    let sign = if from == 0 { "" } else { "*" };
                    readings[to] = Some(format!("{before}{sign}{part}"));
                }
            }
        }
        readings.pop().flatten()
    }
}
