//! Several objects in one clip: adding, choosing, naming, hiding and removing them.

use super::kept::{Kept, LOOKS};
use super::{Session, Step, limits};
use std::collections::{BTreeMap, BTreeSet};
use tracker_core::analysis::Analysis;
use tracker_core::geom::Point;
use tracker_core::project::{Mark, Project, ProjectError, TrackedObject};

/// What the only object of a project is called, until somebody names it.
pub(super) const FIRST: &str = "Object";

/// Objects that are listed, drawn and put in the table. A file can hold any number.
pub(super) const SHOWN: usize = 50;

const NAME: &str = "name of an object";

/// How the core says that an object is measured from where another one started.
const ELSEWHERE: &str = "from the first mark of another object";

/// One of the project's objects, for a list of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its place in the project.
    pub place: usize,
    /// Stays the same when other objects are removed, and is never used again.
    pub number: u32,
    /// Its name, with a number if an earlier object has the same one.
    pub name: String,
    /// Which of the colours and shapes it is drawn with.
    pub look: usize,
    /// Left out of the graph and the video, but not of the table.
    pub is_hidden: bool,
    pub has_marks: bool,
}

impl Session {
    /// The objects in the project's order.
    pub fn objects(&self) -> &[Listed] {
        &self.worked.objects
    }

    /// The one being shown and measured, as [`Self::object`] is.
    pub fn chosen_object(&self) -> &Listed {
        &self.worked.objects[self.object]
    }

    pub fn has_several(&self) -> bool {
        self.worked.objects.len() > 1
    }

    /// The motion of every other object that has marks, by its place.
    pub fn other_analyses(&self) -> impl Iterator<Item = (&Listed, &Analysis)> {
        let others = self.worked.others.iter();
        others.map(|other| (&self.worked.objects[other.place], &other.analysis))
    }

    /// Whether there is anything to draw or to put in a table.
    pub fn has_points(&self) -> bool {
        self.worked.objects.iter().any(|object| object.has_marks)
    }

    /// The marks to draw of each object, with the chosen one last, on top. That one is
    /// drawn even if a file says that it is hidden.
    pub fn marks(&self) -> impl Iterator<Item = (&Listed, &BTreeMap<usize, Mark>)> {
        let objects = self.worked.objects.iter();
        let others = objects.filter(|o| o.place != self.object && !o.is_hidden);
        let all = others.chain([self.chosen_object()]);
        all.map(|object| (object, &self.project().objects[object.place].marks))
    }

    /// Says so if the object chosen is measured from where another one started. That is
    /// how it should be, so it is no warning.
    pub fn measured_from(&self) -> Option<&str> {
        let mut notes = self.analysis().notes.iter();
        let note = notes.find(|note| note.contains(ELSEWHERE));
        note.map(String::as_str)
    }

    /// What to do about curves through places of the others that only moved fast.
    pub(super) fn advice_on_others(&self) -> impl Iterator<Item = String> {
        let others = self.worked.others.iter();
        let others = others.filter(|other| other.analysis.reason.is_advice());
        others.filter_map(|other| {
            let name = &self.worked.objects[other.place].name;
            Some(format!("{name}: {}", other.unchecked.as_ref()?))
        })
    }

    /// What to be wary of in the objects that are not chosen. Only what is about the scale or
    /// the video is the same for all, and told once.
    pub(super) fn notes_on_others(&self) -> Vec<String> {
        let mut told = self.project().notes_for_all();
        let mut each: Vec<String> = Vec::new();
        for other in &self.worked.others {
            let name = &self.worked.objects[other.place].name;
            let doubts = other
                .analysis
                .doubts
                .iter()
                .filter(|doubt| doubt.is_warning());
            each.extend(doubts.map(|doubt| format!("{name}: {doubt}")));
            let unchecked = other.unchecked.iter();
            let unchecked = unchecked.filter(|_| !other.analysis.reason.is_advice());
            let notes = unchecked.chain(&other.analysis.notes);
            let new = notes.filter(|note| !told.contains(note) && !note.contains(ELSEWHERE));
            each.extend(new.map(|note| format!("{name}: {note}")));
        }
        // An object without marks has no notes, and leaves these to the others. It does have
        // the doubt about the distance.
        let own = self.analysis();
        let is_own =
            |note: &String| own.notes.contains(note) || own.distance_doubt.as_ref() == Some(note);
        told.retain(|note| !self.worked.others.is_empty() && !is_own(note));
        told.extend(each);
        told.extend(self.beyond_shown());
        told
    }

    /// Says so if there are more objects than the window and the table have room for.
    pub(super) fn beyond_shown(&self) -> Option<String> {
        let all = self.project().objects.len();
        (all > SHOWN).then(|| {
            format!(
                "This project has {all} objects. Only the first {SHOWN} are shown and saved in \
                 the table."
            )
        })
    }

    /// Whether there is room for one more.
    pub fn can_add_object(&self) -> bool {
        self.is_settled() && self.project().objects.len() < SHOWN
    }

    /// Add an object and be ready for a click on it, where the first one starts.
    pub fn add_object(&mut self) {
        if !self.can_add_object() {
            return;
        }
        let start = self.first_frame();
        let added = self.change_objects("adding an object", |objects, kept| {
            // "Object" beside "Object B" would leave people looking for A.
            if let [only] = &mut objects[..]
                && only.name == FIRST
            {
                only.name = format!("{FIRST} A");
            }
            objects.push(TrackedObject::new(next_name(objects)));
            kept.add();
        });
        if added {
            self.take(self.project().objects.len() - 1);
            self.step = Step::Object;
            self.show(start);
        }
    }

    /// Show and measure this object from now on. One without points needs a click.
    pub fn choose_object(&mut self, place: usize) {
        let Some(object) = self.worked.objects.get(place) else {
            return;
        };
        if !self.is_settled() || place == self.object {
            return;
        }
        let shows = |_: &mut Vec<TrackedObject>, kept: &mut Kept| kept.each[place].hidden = false;
        if object.is_hidden && !self.change_objects("showing an object", shows) {
            return;
        }
        self.take(place);
        if self.step == Step::Graph && !self.is_done(Step::Object) {
            self.step = Step::Object;
            self.show(self.first_frame());
        }
    }

    /// Choose the object with a point near this place on the video, if that can be seen.
    pub fn choose_object_at(&mut self, at: Point, within: f64) {
        let away = self.marks().filter_map(|(object, marks)| {
            let seen = self.seen(object, marks, self.frame);
            let away = seen.map(|mark| mark.pixel.distance(at));
            Some((object.place, away.min_by(f64::total_cmp)?))
        });
        let nearest = away.min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((place, _)) = nearest.filter(|(_, away)| *away <= within) {
            self.choose_object(place);
        }
    }

    /// Give an object a name, as one step to undo until [`Self::settle`]. Nothing
    /// changes if it cannot have that one.
    pub fn name_object(&mut self, place: usize, text: &str) {
        let name = text.trim();
        if self.is_settled()
            && self.check_name(place, name).is_ok()
            && self.project().objects[place].name != name
        {
            self.adjust(NAME, |p| p.objects[place].name = name.to_owned());
        }
    }

    /// Whether an object can have this name, or else why not.
    pub fn check_name(&self, place: usize, text: &str) -> Result<(), String> {
        let name = text.trim();
        if name.is_empty() {
            return Err("Give it a name.".into());
        }
        let mut others = self.worked.objects.iter().filter(|o| o.place != place);
        if others.any(|other| other.name == name) {
            return Err("Another object has this name.".into());
        }
        // The project has the last word on what it can keep.
        let mut trial = Project::new(self.project().clip.clone());
        trial.objects.push(TrackedObject::new(name));
        trial.to_bytes().map_err(|why| match why {
            ProjectError::Unsound(why) => why,
            other => other.to_string(),
        })?;
        Ok(())
    }

    /// Draw an object in this colour and shape. One that has them already takes its
    /// old ones, so that no two look the same.
    pub fn set_look(&mut self, place: usize, look: usize) {
        if !self.is_settled() || look >= LOOKS {
            return;
        }
        self.change_objects("colour of an object", |_, kept| {
            let old = std::mem::replace(&mut kept.each[place].look, look);
            let mut each = kept.each.iter_mut().enumerate();
            if let Some((_, other)) = each.find(|(k, one)| *k != place && one.look == look) {
                other.look = old;
            }
        });
        self.work();
    }

    /// Whether another object would be left to look at.
    pub fn can_hide(&self, place: usize) -> bool {
        let mut others = self.worked.objects.iter().filter(|o| o.place != place);
        self.is_settled() && others.any(|o| o.has_marks && !o.is_hidden)
    }

    /// Leave an object out of the graph and the video, or bring it back.
    pub fn hide_object(&mut self, place: usize, hidden: bool) {
        if !self.is_settled() || (hidden && !self.can_hide(place)) {
            return;
        }
        let label = if hidden {
            "hiding an object"
        } else {
            "showing an object"
        };
        let hid = self.change_objects(label, |_, kept| kept.each[place].hidden = hidden);
        self.work();
        if hid && hidden && place == self.object {
            self.take(self.best_to_show());
        }
    }

    /// Take away all the points of an object, to mark it again from the start.
    pub fn restart_object(&mut self, place: usize) {
        if !self.is_settled() {
            return;
        }
        let start = self.first_frame();
        let cleared = self.change_objects("starting an object again", |objects, kept| {
            let object = &mut objects[place];
            *object = TrackedObject {
                name: std::mem::take(&mut object.name),
                mass: object.mass,
                ..TrackedObject::default()
            };
            kept.each[place].hidden = false;
        });
        if cleared {
            self.take(place);
            self.step = Step::Object;
            self.show(start);
        }
    }

    /// Remove an object with all its points. The last one stays.
    pub fn remove_object(&mut self, place: usize) {
        if !self.is_settled() || !self.has_several() {
            return;
        }
        let removed = self.change_objects("removing an object", |objects, kept| {
            objects.remove(place);
            kept.each.remove(place);
        });
        if !removed {
            return;
        }
        let chosen = self.object;
        // Before anything looks at an object that is gone.
        self.object = chosen - usize::from(place < chosen);
        if place == chosen {
            self.object = 0;
            self.work();
            self.take(self.best_to_show());
        }
        self.work();
        if self.step == Step::Graph && !self.is_done(Step::Object) {
            self.step = Step::Object;
        }
    }

    /// Change the list of objects and what is kept about them in one step, or neither.
    /// Whoever calls this has to see to it that an object is chosen that is there.
    fn change_objects(
        &mut self,
        label: &'static str,
        change: impl FnOnce(&mut Vec<TrackedObject>, &mut Kept),
    ) -> bool {
        let mut after = self.project().clone();
        let mut kept = Kept::of(&after);
        change(&mut after.objects, &mut kept);
        self.refused = kept.save(&mut after).err();
        if self.refused.is_none() {
            self.history
                .edit(label, limits::keeping_up(|project| *project = after));
        }
        self.refused.is_none()
    }

    /// Turn to an object, and leave whatever was going on with the one before.
    pub(super) fn take(&mut self, place: usize) {
        self.pause();
        self.put_away();
        self.put_down();
        self.drop_line();
        self.resizing = None;
        self.trouble = None;
        self.found_nothing = false;
        self.object = place;
        self.work();
    }

    /// The frame of the first mark in use of any object, or else the one on show, if that
    /// is in use.
    fn first_frame(&self) -> usize {
        let objects = self.project().objects.iter();
        let firsts = objects.filter_map(|o| o.marks.keys().find(|frame| self.uses(**frame)));
        let first = firsts.min().copied();
        first.unwrap_or_else(|| self.nearest_used(self.frame))
    }

    /// An object that there is something to see of.
    pub(super) fn best_to_show(&self) -> usize {
        best(self.project())
    }

    /// Undo or redo has changed the project from `before`. Turn to the object that this
    /// was about, so that people see what they have done. Returns whether that is
    /// another one.
    pub(super) fn turn_to_changed(&mut self, before: &Project) -> bool {
        let (old, kept) = (Kept::of(before), Kept::of(self.project()));
        let objects = &self.project().objects[..self.project().objects.len().min(SHOWN)];
        let was = |place: usize| {
            let then = old.place_of(kept.each[place].number);
            then.map(|then| &before.objects[then])
        };
        let chosen = old.each[self.object].number;
        let still = kept.place_of(chosen).filter(|place| *place < SHOWN);
        let differs = |place: &usize| was(*place) != Some(&objects[*place]);
        let mut places = 0..objects.len();
        let place = places
            .clone()
            .find(|place| was(*place).is_none())
            .or(still.filter(differs))
            .or_else(|| places.find(differs))
            .or(still)
            .filter(|place| !kept.each[*place].hidden);
        self.object = place.unwrap_or_else(|| self.best_to_show());
        kept.each[self.object].number != chosen
    }
}

/// The first object with marks that is not hidden, or the first with marks.
pub(super) fn best(project: &Project) -> usize {
    let kept = Kept::of(project);
    let marked = |place: &usize| !project.objects[*place].marks.is_empty();
    let mut places = (0..project.objects.len().min(SHOWN)).filter(marked);
    let shown = places.clone().find(|place| !kept.each[*place].hidden);
    shown.or_else(|| places.next()).unwrap_or(0)
}

/// The project's objects for a list. Two with one name could not be told apart in a
/// table.
pub(super) fn listed(project: &Project) -> Vec<Listed> {
    let kept = Kept::of(project);
    let mut taken = BTreeSet::new();
    let objects = project.objects.iter().zip(&kept.each).take(SHOWN);
    let objects = objects.enumerate().map(|(place, (object, one))| {
        let name = match object.name.trim() {
            "" => FIRST,
            name => name,
        };
        let mut unlike = name.to_owned();
        let mut count = 1;
        while !taken.insert(unlike.clone()) {
            count += 1;
            unlike = format!("{name} ({count})");
        }
        Listed {
            place,
            number: one.number,
            name: unlike,
            look: one.look,
            is_hidden: one.hidden,
            has_marks: !object.marks.is_empty(),
        }
    });
    objects.collect()
}

/// After "Ball A" comes "Ball B", unless there is one already.
fn next_name(objects: &[TrackedObject]) -> String {
    let lettered = |name: &str| {
        let (stem, letter) = name.rsplit_once(' ')?;
        let is_letter = letter.len() == 1 && letter.starts_with(|c: char| c.is_ascii_uppercase());
        is_letter.then(|| stem.to_owned())
    };
    let stem = objects.first().and_then(|first| lettered(&first.name));
    let stem = stem.unwrap_or_else(|| FIRST.to_owned());
    let letters = ('A'..='Z').skip(objects.len()).chain('A'..='Z');
    let mut names = letters.map(|letter| format!("{stem} {letter}"));
    let is_free = |name: &String| objects.iter().all(|object| object.name != *name);
    let free = names.find(is_free);
    free.unwrap_or_else(|| format!("{stem} {}", objects.len() + 1))
}
