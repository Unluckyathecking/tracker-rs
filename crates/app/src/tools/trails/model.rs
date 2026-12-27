//! What was chosen for the track of each object.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use tracker_core::trail::{self, Trail};

pub const KEY: &str = "trails";

/// How many points a track can be cut down to, and how far apart its labels can be.
pub const COUNTS: RangeInclusive<usize> = 1..=1000;

/// As many as a project can have objects.
const MOST: usize = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Reach {
    Nothing,
    Now,
    Last,
    UpToNow,
    #[default]
    Whole,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Label {
    #[default]
    None,
    Name,
    Frame,
    Time,
}

/// The choice for one object. The default is what the window draws by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// The number of the object, which stays when others are removed.
    pub object: u32,
    pub reach: Reach,
    /// For [`Reach::Last`]. Kept for the next time if something else is chosen.
    pub last: usize,
    pub is_joined: bool,
    pub label: Label,
    pub every: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choices {
    pub all: Vec<Choice>,
}

impl Choice {
    pub fn usual(object: u32) -> Self {
        Self {
            object,
            reach: Reach::default(),
            last: 10,
            is_joined: false,
            label: Label::default(),
            every: 1,
        }
    }

    fn trail(self) -> Trail {
        let what = match self.label {
            Label::None => None,
            Label::Name => Some(trail::Label::Name),
            Label::Frame => Some(trail::Label::Frame),
            Label::Time => Some(trail::Label::Time),
        };
        Trail {
            reach: match self.reach {
                Reach::Nothing => trail::Reach::Nothing,
                Reach::Now => trail::Reach::Now,
                Reach::Last => trail::Reach::Last(self.last),
                Reach::UpToNow => trail::Reach::UpToNow,
                Reach::Whole => trail::Reach::Whole,
            },
            is_joined: self.is_joined,
            labels: what.map(|what| trail::Labels {
                what,
                every: self.every,
            }),
        }
    }
}

impl Choices {
    pub fn of(session: &Session) -> Result<Self, String> {
        let choices: Self = session.part(KEY)?;
        let mut objects = BTreeSet::new();
        let is_right = |choice: &Choice| {
            COUNTS.contains(&choice.last)
                && COUNTS.contains(&choice.every)
                && objects.insert(choice.object)
        };
        if choices.all.len() <= MOST && choices.all.iter().all(is_right) {
            Ok(choices)
        } else {
            Err(
                "What this project says about its trails makes no sense, so they look as usual."
                    .into(),
            )
        }
    }

    /// What was chosen for an object, if anything was.
    pub fn get(&self, object: u32) -> Option<Choice> {
        let mut all = self.all.iter();
        all.find(|choice| choice.object == object).copied()
    }

    fn put(&mut self, choice: Choice) {
        self.all.retain(|other| other.object != choice.object);
        // Without a choice the saved video has its own usual look, so none is left behind.
        if choice.trail() != Choice::usual(choice.object).trail() {
            self.all.push(choice);
        }
        self.all.sort_by_key(|choice| choice.object);
    }

    /// Without those of objects that have been removed. Undoing that brings back both.
    fn save(mut self, session: &mut Session, label: &'static str) -> Result<(), String> {
        let numbers: BTreeSet<u32> = session.objects().iter().map(|o| o.number).collect();
        self.all.retain(|choice| numbers.contains(&choice.object));
        session.adjust_part(KEY, label, &self)
    }

    /// Choose for one object. While a number is dragged, everything up to
    /// [`Session::settle`] is one step to undo.
    pub fn choose(session: &mut Session, choice: Choice) -> Result<(), String> {
        let mut choices = Self::of(session)?;
        choices.put(choice);
        choices.save(session, "trail of an object")
    }

    /// The same for every object.
    pub fn choose_for_all(session: &mut Session, choice: Choice) -> Result<(), String> {
        let mut choices = Self::of(session)?;
        for object in session.objects() {
            choices.put(Choice {
                object: object.number,
                ..choice
            });
        }
        session.settle();
        choices.save(session, "trails of all objects")?;
        session.settle();
        Ok(())
    }

    /// Have the window draw an object as it does by itself.
    pub fn forget(session: &mut Session, object: u32) -> Result<(), String> {
        let mut choices = Self::of(session)?;
        choices.all.retain(|choice| choice.object != object);
        session.settle();
        choices.save(session, "usual trail")?;
        session.settle();
        Ok(())
    }

    pub fn trails(&self) -> Vec<(u32, Trail)> {
        let all = self.all.iter();
        all.map(|choice| (choice.object, choice.trail())).collect()
    }
}

/// Why there is nothing to choose yet.
pub fn why_not(session: &Session) -> Option<String> {
    if let Err(why) = Choices::of(session) {
        return Some(why);
    }
    (!session.has_points()).then(|| "There is no track yet. Follow or mark an object first.".into())
}

/// That places are still to be checked, which nothing here may hide.
pub fn about_checks(session: &Session, place: usize) -> Option<String> {
    match session.project().to_check(place).len() {
        0 => None,
        1 => Some("1 place is still to be checked. It is the hollow triangle.".into()),
        n => Some(format!(
            "{n} places are still to be checked. They are the hollow triangles."
        )),
    }
}

/// That there was no room for some of the labels.
pub fn about_labels((drawn, all): (usize, usize)) -> Option<String> {
    (drawn < all).then(|| format!("{drawn} of {all} labels are shown. More would overlap."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{followed, opened};
    use tracker_core::project::Project;

    fn chosen(object: u32) -> Choice {
        Choice {
            reach: Reach::Last,
            last: 7,
            is_joined: true,
            label: Label::Time,
            every: 5,
            ..Choice::usual(object)
        }
    }

    fn joined(object: u32) -> Choice {
        Choice {
            is_joined: true,
            ..Choice::usual(object)
        }
    }

    /// Or the saved video would no longer have its own.
    #[test]
    fn going_back_step_by_step_is_the_usual_look_again() {
        let mut session = followed(0..0);
        let ball = session.objects()[0].number;
        let usual = Choice::usual(ball);
        let time = Choice {
            label: Label::Time,
            last: 3,
            every: 2,
            ..usual
        };
        Choices::choose(&mut session, time).unwrap();
        assert_eq!(Choices::of(&session).unwrap().trails().len(), 1);
        let none = Choice {
            label: Label::None,
            ..time
        };
        Choices::choose(&mut session, none).unwrap();
        assert!(session.project().tools.is_empty());
    }

    #[test]
    fn a_choice_is_kept_for_its_object_and_undone() {
        let mut session = followed(0..0);
        session.add_object();
        session.use_tool(None);
        let [ball, cart] = [0, 1].map(|place| session.objects()[place].number);
        Choices::choose(&mut session, chosen(ball)).unwrap();
        session.settle();
        Choices::choose_for_all(&mut session, joined(ball)).unwrap();
        let now = Choices::of(&session).unwrap();
        assert_eq!(now.all, [ball, cart].map(joined));
        assert_eq!(session.can_undo(), Some("trails of all objects"));
        session.undo();
        let now = Choices::of(&session).unwrap();
        assert_eq!((now.get(ball), now.get(cart)), (Some(chosen(ball)), None));
        Choices::forget(&mut session, ball).unwrap();
        // Nothing is left of it in the file.
        assert!(session.project().tools.is_empty());
        session.undo();
        session.undo();
        assert!(session.project().tools.is_empty());
    }

    /// The numbers of objects are never used again, so nobody else gets this choice.
    #[test]
    fn what_was_chosen_goes_with_its_object() {
        let mut session = followed(0..0);
        session.add_object();
        session.use_tool(None);
        let [ball, cart] = [0, 1].map(|place| session.objects()[place].number);
        Choices::choose(&mut session, chosen(cart)).unwrap();
        session.settle();
        session.remove_object(1);
        session.add_object();
        session.use_tool(None);
        let new = session.objects()[1].number;
        assert_ne!(new, cart);
        assert_eq!(Choices::of(&session).unwrap().get(new), None);
        Choices::choose(&mut session, chosen(ball)).unwrap();
        assert_eq!(Choices::of(&session).unwrap().all, [chosen(ball)]);
    }

    #[test]
    fn damaged_numbers_are_refused_and_kept() {
        let bad = [
            vec![Choice {
                last: 0,
                ..chosen(1)
            }],
            vec![Choice {
                last: 1_000_000,
                ..chosen(1)
            }],
            vec![Choice {
                every: 0,
                ..chosen(1)
            }],
            vec![Choice {
                every: 1001,
                ..chosen(1)
            }],
            vec![chosen(1), chosen(1)],
            (0..1001).map(chosen).collect(),
        ];
        for all in bad {
            let mut opened = opened();
            opened.project.set_part(KEY, &Choices { all }).unwrap();
            let mut session = Session::new(opened);
            let before = session.project().clone();
            assert!(why_not(&session).is_some_and(|why| why.ends_with('.')));
            assert!(Choices::choose(&mut session, chosen(1)).is_err());
            assert!(Choices::forget(&mut session, 1).is_err());
            assert_eq!(session.project(), &before);
        }
    }

    #[test]
    fn a_file_with_unknown_words_or_numbers_is_not_read() {
        let mut project: Project = opened().project;
        let all = vec![chosen(1)];
        project.set_part(KEY, &Choices { all }).unwrap();
        let text = String::from_utf8(project.to_bytes().unwrap()).unwrap();
        // Whatever the spaces in it.
        let good: String = text.split_whitespace().collect();
        let read = |text: &str| -> Result<Choices, String> {
            let project = Project::from_bytes(text.as_bytes());
            project.map_err(|why| why.to_string())?.part(KEY)
        };
        assert_eq!(read(&good).unwrap().all, [chosen(1)]);
        for (from, to) in [
            ("\"Last\"", "\"Next\""),
            ("\"last\":7", "\"last\":-7"),
            ("\"last\":7", "\"last\":7.5"),
            ("\"last\":7", "\"last\":1e300"),
            ("\"every\":5", "\"every\":null"),
            ("\"object\":1", "\"object\":99999999999"),
            ("\"every\":5", "\"every\":5,\"width\":3"),
        ] {
            let bad = good.replacen(from, to, 1);
            assert_ne!(bad, good);
            assert!(read(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn labels_that_do_not_fit_are_told() {
        assert_eq!(about_labels((5, 5)), None);
        let told = about_labels((5, 60)).unwrap();
        assert_eq!(told, "5 of 60 labels are shown. More would overlap.");
    }
}
