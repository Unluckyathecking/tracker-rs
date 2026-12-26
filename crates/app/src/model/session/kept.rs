//! What the window keeps about each object in the project, beside the project's own
//! list: a number that stays the same, a look, and whether it is hidden.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use tracker_core::project::Project;

const KEY: &str = "objects";

/// Said instead of writing over what a later version of the program may have saved.
const UNREADABLE: &str = "What this project says about its objects cannot be read here, so they \
                          stay as they are.";

/// Colours and shapes that objects can have.
pub const LOOKS: usize = 6;

/// Far more objects than anybody adds. A larger number in a file is made up.
const MOST: u32 = 1_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct One {
    /// No other object of the project has had it, so that a tool can keep it. A
    /// place in the list changes when an object before it is removed.
    pub number: u32,
    pub look: usize,
    pub hidden: bool,
}

/// One entry for each object, in the project's order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Kept {
    next: u32,
    pub each: Vec<One>,
}

impl Kept {
    /// What the project says, made to fit its list. It comes from a file, so any of it
    /// can be missing or wrong. What cannot be read only costs colours.
    pub fn of(project: &Project) -> Self {
        let saved: Self = project.part(KEY).unwrap_or_default();
        let mut used = BTreeSet::new();
        let saved_each = (0..project.objects.len()).map(|place| {
            let one = saved.each.get(place)?;
            (one.number < MOST && used.insert(one.number)).then_some(*one)
        });
        let saved_each: Vec<Option<One>> = saved_each.collect();
        let after_last = used.last().map_or(0, |last| last + 1);
        let mut kept = Self {
            next: saved.next.min(MOST).max(after_last),
            each: Vec::new(),
        };
        for (place, one) in saved_each.into_iter().enumerate() {
            let one = one.unwrap_or_else(|| One {
                number: kept.new_number(),
                look: place,
                hidden: false,
            });
            kept.each.push(One {
                look: one.look % LOOKS,
                ..one
            });
        }
        kept
    }

    /// Put it in the project, unless it says only what goes without saying.
    pub fn save(self, project: &mut Project) -> Result<(), String> {
        project
            .part::<Self>(KEY)
            .map_err(|_| UNREADABLE.to_owned())?;
        let mut plain = Self::default();
        for look in 0..self.each.len() {
            let number = plain.new_number();
            plain.each.push(One {
                number,
                look: look % LOOKS,
                hidden: false,
            });
        }
        let part = if self == plain { Self::default() } else { self };
        project.set_part(KEY, &part)
    }

    /// An entry for one more object, with the look that the fewest have.
    pub fn add(&mut self) {
        let having = |look: &usize| self.each.iter().filter(|one| one.look == *look).count();
        let look = (0..LOOKS).min_by_key(having).unwrap_or(0);
        let number = self.new_number();
        self.each.push(One {
            number,
            look,
            hidden: false,
        });
    }

    fn new_number(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    pub fn place_of(&self, number: u32) -> Option<usize> {
        self.each.iter().position(|one| one.number == number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::project;
    use serde::de::DeserializeOwned;
    use tracker_core::project::TrackedObject;

    fn with<T>(objects: usize, part: T) -> Project
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        let mut project = project();
        project.objects = vec![TrackedObject::new("A"); objects];
        project.set_part(KEY, &part).unwrap();
        project
    }

    fn numbered(next: u32, each: &[(u32, usize)]) -> Kept {
        let one = |&(number, look): &(u32, usize)| One {
            number,
            look,
            hidden: false,
        };
        Kept {
            next,
            each: each.iter().map(one).collect(),
        }
    }

    #[test]
    fn whatever_a_file_says_each_object_has_a_number_and_a_look() {
        for project in [
            with(8, "nonsense".to_owned()),
            with(8, vec![-1]),
            with(8, numbered(0, &[(7, 1), (7, 1)])),
            with(8, numbered(3, &[(u32::MAX, 9_000_000)])),
            with(8, numbered(u32::MAX, &[(1, 5); 50])),
        ] {
            let kept = Kept::of(&project);
            let numbers: BTreeSet<u32> = kept.each.iter().map(|one| one.number).collect();
            assert_eq!((kept.each.len(), numbers.len()), (8, 8), "{kept:?}");
            assert!(kept.each.iter().all(|one| one.look < LOOKS), "{kept:?}");
        }
    }

    #[test]
    fn a_number_is_never_given_twice() {
        let mut project = with(2, Kept::default());
        let mut kept = Kept::of(&project);
        kept.each.pop();
        project.objects.pop();
        kept.save(&mut project).unwrap();
        let mut kept = Kept::of(&project);
        kept.add();
        let numbers: Vec<u32> = kept.each.iter().map(|one| one.number).collect();
        assert_eq!(numbers, [0, 2]);
    }

    #[test]
    fn nothing_is_saved_for_objects_as_they_come() {
        let mut project = with(3, Kept::default());
        Kept::of(&project).save(&mut project).unwrap();
        assert!(project.tools.is_empty());
    }

    #[test]
    fn what_a_later_version_saved_is_not_written_over() {
        #[derive(Default, PartialEq, Serialize, Deserialize)]
        struct Later {
            each: Vec<LaterOne>,
        }
        #[derive(PartialEq, Serialize, Deserialize)]
        struct LaterOne {
            number: u32,
            pattern: String,
        }
        let one = LaterOne {
            number: 3,
            pattern: "stripes".into(),
        };
        let mut project = with(1, Later { each: vec![one] });
        let before = project.clone();
        let mut kept = Kept::of(&project);
        kept.each[0].hidden = true;
        assert_eq!(kept.save(&mut project), Err(UNREADABLE.into()));
        assert_eq!(project, before);
    }
}
