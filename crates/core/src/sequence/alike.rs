//! Which pictures belong together, from their names alone.

use super::{Gap, Part, Sequence, natural_order, parts};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Names sorted into runs. Those of a run differ in one number and in nothing else.
pub struct Alike {
    /// For each name, what it has in common with others if one of its numbers is passed
    /// over, for each number in turn.
    keys: Vec<Vec<u64>>,
    /// Names with the same, by their place in the list.
    groups: HashMap<u64, Vec<usize>>,
}

impl Alike {
    pub fn new<S: AsRef<str>>(names: &[S]) -> Self {
        let keys: Vec<_> = names.iter().map(|name| keys(name.as_ref())).collect();
        let mut groups: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, key) in keys
            .iter()
            .enumerate()
            .flat_map(|(i, k)| k.iter().map(move |k| (i, k)))
        {
            groups.entry(*key).or_default().push(i);
        }
        Self { keys, groups }
    }

    /// The longest run that a name belongs to, by places in the list. If there are two,
    /// the one that counts with the later number, as in `camera1_0005`. A name without
    /// company is a run of its own.
    pub fn run_of(&self, name: usize) -> Vec<usize> {
        self.longest(name, |_| true)
    }

    /// Every name in one run each, the runs in the order of their first names.
    pub fn runs<S: AsRef<str>>(&self, names: &[S]) -> Vec<Vec<usize>> {
        let mut order: Vec<usize> = (0..names.len()).collect();
        order.sort_by(|a, b| natural_order(names[*a].as_ref(), names[*b].as_ref()));
        let mut is_taken = vec![false; names.len()];
        let mut runs = Vec::new();
        for name in order {
            if !is_taken[name] {
                let run = self.longest(name, |other| !is_taken[other]);
                run.iter().for_each(|i| is_taken[*i] = true);
                runs.push(run);
            }
        }
        runs
    }

    fn longest(&self, name: usize, is_free: impl Fn(usize) -> bool) -> Vec<usize> {
        let run = |key: &u64| -> Vec<usize> {
            let all = self.groups[key].iter().copied();
            all.filter(|i| is_free(*i)).collect()
        };
        let runs = self.keys[name].iter().map(run);
        runs.max_by_key(Vec::len).unwrap_or_else(|| vec![name])
    }
}

/// One for each number in a name: all of the name but that number.
fn keys(name: &str) -> Vec<u64> {
    let parts: Vec<Part> = parts(name).collect();
    let numbers = parts.iter().enumerate();
    let numbers = numbers.filter(|(_, part)| matches!(part, Part::Number(_)));
    let key = |left_out: usize| {
        let mut hasher = DefaultHasher::new();
        left_out.hash(&mut hasher);
        for (i, part) in parts.iter().enumerate().filter(|(i, _)| *i != left_out) {
            i.hash(&mut hasher);
            match part {
                Part::Number(digits) => digits.trim_start_matches('0').hash(&mut hasher),
                Part::Text(text) => text.to_lowercase().hash(&mut hasher),
            }
        }
        hasher.finish()
    };
    numbers.map(|(i, _)| key(i)).collect()
}

/// How many pictures one sequence can have. At a thousand a second that is a quarter of
/// an hour.
pub const MOST: usize = 1_000_000;

/// Which numbers the pictures of a sequence have, so that the same ones can be found again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered {
    /// How much the number goes up by from one picture to the next.
    step: u64,
    /// The first and last number of each stretch in which none is missing.
    stretches: Vec<(u64, u64)>,
}

impl Numbered {
    /// How many pictures there are. `None` if the numbers make no sense or there are more
    /// than [`MOST`], as they can come from a file.
    pub fn count(&self) -> Option<usize> {
        let mut count: u64 = 0;
        let mut before = None;
        for (first, last) in &self.stretches {
            let is_next = before.is_none_or(|before| *first > before);
            let length = last.checked_sub(*first)?;
            if self.step == 0 || length % self.step != 0 || !is_next {
                return None;
            }
            count = count.checked_add((length / self.step).checked_add(1)?)?;
            before = Some(*last);
        }
        let count = usize::try_from(count).ok()?;
        (1..=MOST).contains(&count).then_some(count)
    }

    /// Every number in order. Only for numbers that [`Self::count`] has found sound.
    fn all(&self) -> impl Iterator<Item = u64> {
        let step = usize::try_from(self.step.max(1)).unwrap_or(usize::MAX);
        let stretches = self.stretches.iter();
        stretches.flat_map(move |(first, last)| (*first..=*last).step_by(step))
    }

    /// Find the same pictures among other names, which may be named another way before and
    /// after the number, as `like` is. Gives their places in the list, in order.
    ///
    /// # Errors
    /// Those that are not there.
    pub fn find<S: AsRef<str>>(&self, names: &[S], like: &str) -> Result<Vec<usize>, Vec<Gap>> {
        // One picture alone was given no number.
        if self.count() == Some(1) {
            let same = names.iter().position(|name| name.as_ref() == like);
            return same.map(|i| vec![i]).ok_or_else(|| self.gaps_in(&[]));
        }
        let wanted = keys(like);
        let mut by_number: Vec<BTreeMap<u64, usize>> = vec![BTreeMap::new(); wanted.len()];
        for (i, name) in names.iter().enumerate() {
            let name = name.as_ref();
            for (place, _) in keys(name)
                .iter()
                .zip(&wanted)
                .enumerate()
                .filter(|(_, (a, b))| a == b)
            {
                let digits = parts(name).filter_map(|part| match part {
                    Part::Number(digits) => digits.parse().ok(),
                    Part::Text(_) => None,
                });
                if let Some(number) = digits.into_iter().nth(place) {
                    by_number[place].entry(number).or_insert(i);
                }
            }
        }
        let missing =
            |has: &BTreeMap<u64, usize>| self.all().filter(|n| !has.contains_key(n)).count();
        // The later number again, if two would do.
        let best = by_number.iter().rev().min_by_key(|has| missing(has));
        let Some(has) = best else {
            return Err(self.gaps_in(&[]));
        };
        let found: Vec<(u64, Option<usize>)> =
            self.all().map(|n| (n, has.get(&n).copied())).collect();
        let places: Option<Vec<usize>> = found.iter().map(|(_, place)| *place).collect();
        places.ok_or_else(|| {
            let there: Vec<u64> = found
                .iter()
                .filter(|(_, i)| i.is_some())
                .map(|(n, _)| *n)
                .collect();
            self.gaps_in(&there)
        })
    }

    /// The stretches of these numbers that are not among those given, which are in order.
    fn gaps_in(&self, there: &[u64]) -> Vec<Gap> {
        let mut gaps: Vec<Gap> = Vec::new();
        let mut is_open = false;
        for number in self.all() {
            if there.binary_search(&number).is_ok() {
                is_open = false;
                continue;
            }
            match gaps.last_mut().filter(|_| is_open) {
                Some(gap) => gap.last = number,
                None => gaps.push(Gap {
                    first: number,
                    last: number,
                }),
            }
            is_open = true;
        }
        gaps
    }
}

impl Sequence {
    /// How many pictures lie between the first and each one, counting those missing.
    pub fn steps(&self) -> impl Iterator<Item = u64> {
        let first = self.numbers[0];
        self.numbers.iter().map(move |n| (n - first) / self.step)
    }

    pub fn numbered(&self) -> Numbered {
        let mut stretches: Vec<(u64, u64)> = Vec::new();
        for number in &self.numbers {
            match stretches.last_mut() {
                Some((_, last)) if number - *last == self.step => *last = *number,
                _ => stretches.push((*number, *number)),
            }
        }
        Numbered {
            step: self.step,
            stretches,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str], name: &str) -> Vec<String> {
        let i = names.iter().position(|n| *n == name).unwrap();
        let run = Alike::new(names).run_of(i);
        run.into_iter().map(|i| names[i].to_owned()).collect()
    }

    #[test]
    fn a_run_differs_in_one_number_only() {
        let names = [
            "ball 1.png",
            "ball 10.png",
            "Ball 2.PNG",
            "ball 2.jpg",
            "notes.png",
            "ball.png",
            "drop 1.png",
        ];
        assert_eq!(
            found(&names, "ball 10.png"),
            ["ball 1.png", "ball 10.png", "Ball 2.PNG"]
        );
        assert_eq!(found(&names, "ball 2.jpg"), ["ball 2.jpg"]);
        assert_eq!(found(&names, "notes.png"), ["notes.png"]);
    }

    #[test]
    fn of_two_numbers_the_one_that_counts_is_taken() {
        let names = [
            "cam1_1.png",
            "cam1_2.png",
            "cam1_3.png",
            "cam2_1.png",
            "cam2_2.png",
        ];
        assert_eq!(found(&names, "cam1_1.png"), &names[..3]);
        assert_eq!(found(&names, "cam2_1.png"), &names[3..]);
        let runs = Alike::new(&names).runs(&names);
        assert_eq!(runs, [vec![0, 1, 2], vec![3, 4]]);
    }

    #[test]
    fn every_name_is_in_one_run() {
        let names = ["b2.png", "x.png", "a1.png", "b10.png", "a2.png"];
        let runs = Alike::new(&names).runs(&names);
        assert_eq!(runs, [vec![2, 4], vec![0, 3], vec![1]]);
    }

    fn numbered(names: &[&str]) -> Numbered {
        Sequence::new(names, 1.0).unwrap().numbered()
    }

    #[test]
    fn the_same_pictures_are_found_under_another_name_and_among_more() {
        let used = numbered(&["a5.png", "a6.png", "a8.png"]);
        assert_eq!(used.count(), Some(3));
        let now = [
            "b 1 008.png",
            "b 1 005.png",
            "b 1 006.png",
            "b 1 007.png",
            "b 2 005.png",
        ];
        assert_eq!(used.find(&now, "b 1 007.png"), Ok(vec![1, 2, 0]));
        let missing = used.find(&["a5.png"], "a5.png").unwrap_err();
        assert_eq!(missing, [Gap { first: 6, last: 8 }]);
        assert!(used.find(&["a.png"], "a.png").is_err());
        let one = numbered(&["a5.png"]);
        assert_eq!(one.find(&["a4.png", "a5.png"], "a5.png"), Ok(vec![1]));
        assert!(one.find(&["a4.png"], "a5.png").is_err());
    }

    #[test]
    fn numbers_from_a_damaged_file_are_refused() {
        let count = |step, stretches: &[(u64, u64)]| {
            Numbered {
                step,
                stretches: stretches.to_vec(),
            }
            .count()
        };
        assert_eq!(count(2, &[(1, 5), (9, 9)]), Some(4));
        for (step, stretches) in [
            (0, &[(1, 5)][..]),
            (2, &[(1, 4)]),
            (1, &[(5, 1)]),
            (1, &[(1, 5), (5, 6)]),
            (1, &[]),
            (1, &[(0, u64::MAX)]),
        ] {
            assert_eq!(count(step, stretches), None, "{step} {stretches:?}");
        }
    }
}
