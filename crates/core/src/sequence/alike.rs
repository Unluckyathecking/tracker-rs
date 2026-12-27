//! Which pictures belong together, from their names alone.

use super::{Gap, Part, Sequence, natural_order, parts};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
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

    /// The runs that a name may belong to, by places in the list. The one that counts with
    /// the last number comes first, as in `camera1_0005`. If another number gives a longer
    /// one, as with 5 trials of 4 pictures, nobody can tell from the names which is meant,
    /// so that one follows. A name without company is a run of its own.
    pub fn runs_of(&self, name: usize) -> Vec<Vec<usize>> {
        let last = self.run(name, Meant::Last, |_| true);
        let longest = self.run(name, Meant::Longest, |_| true);
        if longest.len() > last.len() {
            vec![last, longest]
        } else {
            vec![last]
        }
    }

    /// Every name in a run, the runs in the order of their first names. Where nobody can
    /// tell which number counts, the runs by the other one come after them.
    pub fn runs<S: AsRef<str>>(&self, names: &[S]) -> Vec<Vec<usize>> {
        let mut runs = self.sorted(names, Meant::Last);
        let others = self.sorted(names, Meant::Longest);
        let known: HashSet<Vec<usize>> = runs.iter().cloned().collect();
        let is_new = |run: &Vec<usize>| run.len() > 1 && !known.contains(run);
        runs.extend(others.into_iter().filter(is_new));
        runs
    }

    /// Every name in one run each.
    fn sorted<S: AsRef<str>>(&self, names: &[S], meant: Meant) -> Vec<Vec<usize>> {
        let mut order: Vec<usize> = (0..names.len()).collect();
        order.sort_by(|a, b| natural_order(names[*a].as_ref(), names[*b].as_ref()));
        let mut is_taken = vec![false; names.len()];
        let mut runs = Vec::new();
        for name in order {
            if !is_taken[name] {
                let run = self.run(name, meant, |other| !is_taken[other]);
                run.iter().for_each(|i| is_taken[*i] = true);
                runs.push(run);
            }
        }
        runs
    }

    fn run(&self, name: usize, meant: Meant, is_free: impl Fn(usize) -> bool) -> Vec<usize> {
        let run = |key: &u64| -> Vec<usize> {
            let all = self.groups[key].iter().copied();
            all.filter(|i| is_free(*i)).collect()
        };
        let mut runs = self.keys[name].iter().map(run);
        let run = match meant {
            Meant::Last => runs.rfind(|run| run.len() > 1),
            Meant::Longest => runs.max_by_key(Vec::len),
        };
        run.unwrap_or_else(|| vec![name])
    }
}

/// Which number counts the pictures, if several change.
#[derive(Clone, Copy)]
enum Meant {
    Last,
    /// The one with the most pictures, or the last of those.
    Longest,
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

/// A name with another number in place of the one that counts, as long as that if it begins
/// with zeros.
fn renumbered(name: &str, counts: usize, number: u64) -> String {
    let mut place = 0;
    let part = |part| match part {
        Part::Text(text) => text.to_owned(),
        Part::Number(digits) => {
            place += 1;
            match digits.len() {
                _ if place - 1 != counts => digits.to_owned(),
                length if digits.starts_with('0') => format!("{number:0length$}"),
                _ => number.to_string(),
            }
        }
    };
    parts(name).map(part).collect()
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

    /// How far apart the numbers of two pictures are if none is missing between them.
    pub fn step(&self) -> u64 {
        self.step
    }

    /// The number of the first picture.
    pub fn first(&self) -> u64 {
        self.stretches.first().map_or(0, |stretch| stretch.0)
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
        let (_, found) = self.look_for(names, like);
        let places: Option<Vec<usize>> = found.iter().map(|(_, place)| *place).collect();
        places.ok_or_else(|| {
            let there = found.iter().filter(|(_, place)| place.is_some());
            let there: Vec<u64> = there.map(|(number, _)| *number).collect();
            self.gaps_in(&there)
        })
    }

    /// As [`find`](Self::find), if only some are there. The others are given the names that
    /// they would have. `None` if there are none at all.
    pub fn find_some<S: AsRef<str>>(&self, names: &[S], like: &str) -> Option<Vec<String>> {
        let (counts, found) = self.look_for(names, like);
        found.iter().find(|(_, place)| place.is_some())?;
        let named = |(number, place): &(u64, Option<usize>)| match place {
            Some(i) => names[*i].as_ref().to_owned(),
            None => renumbered(like, counts, *number),
        };
        Some(found.iter().map(named).collect())
    }

    /// Which of the numbers in the names counts, and each number with its place in the list.
    fn look_for<S: AsRef<str>>(
        &self,
        names: &[S],
        like: &str,
    ) -> (usize, Vec<(u64, Option<usize>)>) {
        // One picture alone was given no number.
        if self.count() == Some(1) {
            let same = names.iter().position(|name| name.as_ref() == like);
            return (0, self.all().map(|number| (number, same)).collect());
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
        let best = by_number.iter().enumerate().rev();
        let best = best.min_by_key(|(_, has)| missing(has));
        let place = |number| best.and_then(|(_, has)| has.get(&number).copied());
        let found = self.all().map(|number| (number, place(number))).collect();
        (best.map_or(0, |(counts, _)| counts), found)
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
        let runs = Alike::new(names).runs_of(i);
        assert_eq!(runs.len(), 1);
        runs[0].iter().map(|i| names[*i].to_owned()).collect()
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
    fn trials_are_not_mixed_without_asking() {
        let names: Vec<String> = (1..=5)
            .flat_map(|trial| (1..=4).map(move |i| format!("trial{trial}_{i}.png")))
            .collect();
        let alike = Alike::new(&names);
        assert_eq!(alike.runs_of(1), [vec![0, 1, 2, 3], vec![1, 5, 9, 13, 17]]);
        let runs = alike.runs(&names);
        let trials: Vec<Vec<usize>> = (0..5).map(|t| (4 * t..4 * t + 4).collect()).collect();
        assert_eq!(runs[..5], trials);
        assert_eq!(runs[5], [0, 4, 8, 12, 16]);
        assert_eq!(runs.len(), 9);
    }

    #[test]
    fn missing_ones_are_given_the_names_they_would_have() {
        let used = numbered(&["a005.png", "a006.png", "a007.png"]);
        let left = used.find_some(&["b 2 007.png"], "b 2 005.png");
        let all = ["b 2 005.png", "b 2 006.png", "b 2 007.png"].map(String::from);
        assert_eq!(left, Some(all.to_vec()));
        assert_eq!(used.find_some(&["c.png", "a004.png"], "a005.png"), None);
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
