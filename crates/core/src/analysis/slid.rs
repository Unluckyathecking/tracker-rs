//! A circle that may have slid along the object while it was followed.

use super::runs::is_wanted;
use crate::project::{Project, TrackedObject};

/// The first frame in use whose place may be on another part than was clicked.
pub(super) fn first(project: &Project, object: &TrackedObject) -> Option<usize> {
    let mut marks = object.marks.iter();
    marks.find_map(|(frame, mark)| {
        let from = object.slid.get(&mark.run?)?;
        (frame >= from && is_wanted(project, object, *frame)).then_some(*frame)
    })
}
