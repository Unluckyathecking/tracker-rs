//! Numbered pictures treated as a video.
//!
//! This works out the order and the times from the names alone. Reading the files
//! is someone else's job.

mod alike;
mod clock;

pub use alike::{Alike, MOST, Numbered};

use std::cmp::Ordering;
use std::iter;
use thiserror::Error;

/// Numbered pictures in order, each with its time.
///
/// Times come from the numbers in the names, not from counting files, so a missing
/// picture leaves a gap in time instead of moving all the later ones.
#[derive(Clone, Debug, PartialEq)]
pub struct Sequence {
    names: Vec<String>,
    numbers: Vec<u64>,
    /// How much the number goes up by from one picture to the next.
    step: u64,
    rate: f64,
    /// How long the numbers are, if they are all as long.
    digits: Option<usize>,
}

/// A run of missing numbers, counting by the sequence's own step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub first: u64,
    pub last: u64,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum SequenceError {
    #[error("There are no pictures.")]
    Empty,
    #[error("The pictures per second must be a positive number.")]
    BadRate,
    #[error(
        "{0} and {1} are named differently. Choose pictures whose names differ only in their number."
    )]
    Mixed(String, String),
    #[error(
        "More than one number changes between {0} and the other names, so the order is unclear. Rename the pictures with one running number."
    )]
    Unclear(String),
    #[error("{0} and {1} have the same number. Remove one of them.")]
    Duplicate(String, String),
    #[error("The number in {0} is too long.")]
    TooLong(String),
    #[error("The size of every picture is needed, but {given} are known out of {needed}.")]
    SizesMissing { given: usize, needed: usize },
    #[error("{name} is {} x {}, but {first_name} is {} x {}. All must be the same size.", size.0, size.1, first_size.0, first_size.1)]
    SizeDiffers {
        name: String,
        size: (usize, usize),
        first_name: String,
        first_size: (usize, usize),
    },
}

impl Sequence {
    /// Put pictures in order from their file names, given in any order and without
    /// folders. `rate` is how many were taken each second, counting any that are
    /// missing. If all the numbers are even steps apart, one step counts as one
    /// picture, and [`Sequence::notes`] says so.
    pub fn new<S: AsRef<str>>(names: &[S], rate: f64) -> Result<Self, SequenceError> {
        let mut names: Vec<String> = names.iter().map(|n| n.as_ref().to_owned()).collect();
        if names.is_empty() {
            return Err(SequenceError::Empty);
        }
        names.sort_by(|a, b| natural_order(a, b));
        let (numbers, digits) = numbers(&names)?;
        let steps = numbers.windows(2).map(|n| n[1] - n[0]);
        let step = steps.fold(0, gcd).max(1);
        let sequence = Self {
            names,
            numbers,
            step,
            rate,
            digits,
        };
        let last = sequence.time(sequence.names.len() - 1);
        if !(rate.is_finite() && rate > 0.0 && last.is_finite()) {
            return Err(SequenceError::BadRate);
        }
        Ok(sequence)
    }

    /// File names in order.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn frame_count(&self) -> usize {
        self.names.len()
    }

    /// Seconds from the first picture to picture `index`, or to the last one.
    pub fn time(&self, index: usize) -> f64 {
        let i = index.min(self.numbers.len() - 1);
        let steps = (self.numbers[i] - self.numbers[0]) / self.step;
        steps as f64 / self.rate
    }

    /// Numbers that no picture has, between the first and the last.
    pub fn gaps(&self) -> Vec<Gap> {
        let pairs = self.numbers.windows(2);
        let gap = |n: &[u64]| {
            (n[1] - n[0] > self.step).then(|| Gap {
                first: n[0] + self.step,
                last: n[1] - self.step,
            })
        };
        pairs.filter_map(gap).collect()
    }

    /// What the user should know about how the names were read. Often nothing.
    pub fn notes(&self) -> Vec<String> {
        const SHOWN: usize = 5;
        let mut notes = Vec::new();
        if self.step > 1 {
            notes.push(format!(
                "The numbers go up in steps of {0}, and each step is taken as one picture. If the pictures between were taken and then removed, speeds will come out {0} times too high. To put that right, divide the pictures per second by {0}.",
                self.step
            ));
        }
        let gaps = self.gaps();
        if !gaps.is_empty() {
            let mut list: Vec<String> = gaps.iter().take(SHOWN).map(Gap::to_string).collect();
            if gaps.len() > SHOWN {
                list.push(format!("and {} more gaps", gaps.len() - SHOWN));
            }
            notes.push(format!(
                "Missing pictures: {}. The times allow for them.",
                list.join(", ")
            ));
        }
        notes
    }

    /// The size that all pictures share, from their sizes in order.
    pub fn common_size(&self, sizes: &[(usize, usize)]) -> Result<(usize, usize), SequenceError> {
        if sizes.len() != self.names.len() {
            return Err(SequenceError::SizesMissing {
                given: sizes.len(),
                needed: self.names.len(),
            });
        }
        let first = sizes[0];
        match sizes.iter().position(|s| *s != first) {
            None => Ok(first),
            Some(i) => Err(SequenceError::SizeDiffers {
                name: self.names[i].clone(),
                size: sizes[i],
                first_name: self.names[0].clone(),
                first_size: first,
            }),
        }
    }
}

impl std::fmt::Display for Gap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.first == self.last {
            write!(f, "{}", self.first)
        } else {
            write!(f, "{} to {}", self.first, self.last)
        }
    }
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The number of each picture, from names in order. Exactly one number may change
/// from name to name, and nothing else. Also how many digits they have, if all have as many.
fn numbers(names: &[String]) -> Result<(Vec<u64>, Option<usize>), SequenceError> {
    let first: Vec<Part> = parts(&names[0]).collect();
    let mut changing = None;
    for name in &names[1..] {
        let these: Vec<Part> = parts(name).collect();
        let alike = |(a, b): (&Part, &Part)| match (a, b) {
            (Part::Number(_), Part::Number(_)) => true,
            _ => a.order(b) == Ordering::Equal,
        };
        if these.len() != first.len() || !first.iter().zip(&these).all(alike) {
            return Err(SequenceError::Mixed(names[0].clone(), name.clone()));
        }
        for i in 0..first.len() {
            if first[i].order(&these[i]) != Ordering::Equal && *changing.get_or_insert(i) != i {
                return Err(SequenceError::Unclear(name.clone()));
            }
        }
    }
    let Some(place) = changing else {
        // One picture needs no number. Several with the same one are copies.
        return match names {
            [_] => Ok((vec![0], None)),
            _ => Err(SequenceError::Duplicate(names[0].clone(), names[1].clone())),
        };
    };
    let number = |name: &String| match parts(name).nth(place) {
        Some(Part::Number(digits)) => digits
            .parse()
            .map_err(|_| SequenceError::TooLong(name.clone())),
        _ => Err(SequenceError::Unclear(name.clone())),
    };
    let numbers: Vec<u64> = names.iter().map(number).collect::<Result<_, _>>()?;
    let length = |name: &String| match parts(name).nth(place) {
        Some(Part::Number(digits)) => digits.len(),
        _ => 0,
    };
    let first = length(&names[0]);
    let digits = names.iter().all(|n| length(n) == first).then_some(first);
    match numbers.windows(2).position(|n| n[0] == n[1]) {
        None => Ok((numbers, digits)),
        Some(i) => Err(SequenceError::Duplicate(
            names[i].clone(),
            names[i + 1].clone(),
        )),
    }
}

/// Order names as a person would, so that `img2` comes before `img10`. Capitals
/// and leading zeros count only between names that are otherwise the same.
pub fn natural_order(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (parts(a), parts(b));
    loop {
        let order = match (left.next(), right.next()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(x), Some(y)) => x.order(&y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// A run of digits, or a run of anything else.
enum Part<'a> {
    Number(&'a str),
    Text(&'a str),
}

impl Part<'_> {
    /// Numbers come before text. They are compared as digits, so that no length is
    /// too long.
    fn order(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => {
                let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
                a.len().cmp(&b.len()).then_with(|| a.cmp(b))
            }
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
            (Self::Text(a), Self::Text(b)) => {
                let small = |s: &str| s.to_lowercase();
                small(a).cmp(&small(b))
            }
        }
    }
}

fn parts(name: &str) -> impl Iterator<Item = Part<'_>> {
    let mut rest = name;
    iter::from_fn(move || {
        let digits = rest.chars().next()?.is_ascii_digit();
        let end = rest.find(|c: char| c.is_ascii_digit() != digits);
        let (part, after) = rest.split_at(end.unwrap_or(rest.len()));
        rest = after;
        Some(if digits {
            Part::Number(part)
        } else {
            Part::Text(part)
        })
    })
}
