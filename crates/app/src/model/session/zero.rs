//! Telling when a change to one object moves the zero of the others.
//!
//! All objects are measured from the first point of the first one that has any. Its
//! numbers start from nothing, but those of the others change with it.

use super::objects::Listed;
use std::collections::BTreeSet;
use tracker_core::geom::Point;
use tracker_core::project::Project;

/// What the objects were measured from, and which had points in use.
#[derive(Clone, Debug, Default)]
pub(super) struct Basis {
    objects: Vec<Listed>,
    /// The numbers of those with points in the part of the video that is used.
    used: BTreeSet<u32>,
    /// None where the user has placed the zero, as no object moves that.
    time: Option<f64>,
    place: Option<Point>,
}

impl Basis {
    pub fn of(project: &Project, objects: &[Listed]) -> Self {
        let is_used = |frame: usize| project.range.is_none_or(|range| range.uses(frame));
        let with_points = objects.iter().filter(|object| {
            let mut frames = project.objects[object.place].marks.keys();
            frames.any(|frame| is_used(*frame))
        });
        let zero = project.zero();
        Self {
            objects: objects.to_vec(),
            used: with_points.map(|object| object.number).collect(),
            time: project.time_origin.is_none().then_some(zero.time),
            place: project.calibration.origin.is_none().then_some(zero.place),
        }
    }

    /// The object that the others are measured from.
    fn owner(&self) -> Option<&Listed> {
        let mut objects = self.objects.iter();
        objects.find(|object| self.used.contains(&object.number))
    }

    /// The same, but with the names that the objects have now.
    pub fn renamed(mut self, now: &Self) -> Self {
        for object in &mut self.objects {
            let same = now.objects.iter().find(|o| o.number == object.number);
            if let Some(same) = same {
                object.name.clone_from(&same.name);
            }
        }
        self
    }

    /// Which objects are measured from somewhere else than `before`, and why, if the
    /// points of another object did that.
    pub fn moved_since(&self, before: &Self) -> Option<String> {
        let (old, new) = (before.owner()?, self.owner()?);
        let place = differs(before.place, self.place);
        if !place && !differs(before.time, self.time) {
            return None;
        }
        let is_same = old.number == new.number;
        // An object whose own first point moved shows that by itself.
        let is_told = |object: &&Listed| {
            let number = object.number;
            self.used.contains(&number)
                && before.used.contains(&number)
                && !(is_same && number == new.number)
        };
        let told: Vec<&Listed> = self.objects.iter().filter(is_told).collect();
        let (who, is_own) = match told[..] {
            [] => return None,
            [one] => (format!("{} is", one.name), one.number == new.number),
            _ => ("The other objects are".to_owned(), false),
        };
        let measured = if place { "measured" } else { "timed" };
        let from = match (is_own, is_same) {
            (true, _) => "its own first point".to_owned(),
            (_, true) => format!("the new first point of {}", new.name),
            _ => format!("the first point of {}", new.name),
        };
        let why = self.why_not(old).unwrap_or_default();
        Some(format!("{who} now {measured} from {from}{why}."))
    }

    /// Why nothing is measured from this object any more, if it has no points in use.
    fn why_not(&self, old: &Listed) -> Option<String> {
        if self.used.contains(&old.number) {
            return None;
        }
        let name = &old.name;
        let now = self.objects.iter().find(|o| o.number == old.number);
        Some(match now {
            None => format!(", because you removed {name}"),
            Some(now) if now.has_marks => {
                format!(", because {name} has no points in the part you use")
            }
            Some(_) => format!(", because {name} has no points now"),
        })
    }
}

/// Whether there are two, and they are not the same.
fn differs<T: PartialEq>(a: Option<T>, b: Option<T>) -> bool {
    a.zip(b).is_some_and(|(a, b)| a != b)
}
