//! The motion as seen from the other object, for each point of the one that is chosen.

use super::model::{Settings, listed};
use super::words;
use crate::model::Session;
use tracker_core::analysis::Apart;

#[derive(Debug, Default)]
pub struct Work {
    /// One for each row of the analysis. Nothing where the other was not found.
    pub rows: Vec<Option<Apart>>,
    /// What to know before trusting the numbers.
    pub notes: Vec<String>,
}

impl Work {
    /// Or why nothing can be worked out.
    pub fn of(session: &Session, settings: Settings) -> Result<Self, String> {
        let number = settings.from.ok_or("Nothing is chosen to measure from.")?;
        let from = listed(session, number).ok_or(words::GONE)?;
        let own = session.chosen_object();
        if from.number == own.number {
            return Err(words::from_itself(&own.name));
        }
        if settings.is_fixed
            && let Some(why) = words::no_camera(session.analysis().coverage().tilt)
        {
            return Err(why.into());
        }
        if !own.has_marks || !from.has_marks {
            let name = if own.has_marks { &from.name } else { &own.name };
            return Err(words::without_points(name));
        }
        let project = session.project();
        let [object, other] = [own, from].map(|listed| &project.objects[listed.place]);
        let found = project
            .relative(object, other)
            .map_err(|why| why.to_string())?;
        let rows = session.analysis().rows.iter().map(|row| {
            let at = found.rows.binary_search_by_key(&row.frame, |r| r.frame);
            at.ok().map(|at| found.rows[at])
        });
        let rows: Vec<Option<Apart>> = rows.collect();
        if rows.iter().all(Option::is_none) {
            return Err(words::never_together(&own.name, &from.name));
        }
        Ok(Self {
            notes: words::notes(&found, &rows, &from.name),
            rows,
        })
    }
}
