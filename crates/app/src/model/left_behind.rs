//! Work that was not saved when the program last stopped without warning.

use std::time::{Duration, SystemTime};
use tracker_core::project::Project;

/// One piece of work, offered to the user.
#[derive(Clone, Debug, PartialEq)]
pub struct LeftBehind {
    /// Tells it from the others.
    pub id: u64,
    /// When it was last kept.
    pub time: SystemTime,
    pub work: Result<Box<Project>, Unreadable>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub why: String,
    /// Whether nothing can ever read it. A newer version of the program may be able
    /// to read some that this one cannot.
    pub for_good: bool,
}

/// What the user decided about work left behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// This one is open now. The others are left for the next time.
    Recovered(u64),
    Discard(u64),
    /// Leave them all for the next time the program starts.
    Later,
}

impl LeftBehind {
    /// What it is, in a line.
    pub fn title(&self, now: SystemTime) -> String {
        let age = age(now.duration_since(self.time).unwrap_or_default());
        let Ok(project) = &self.work else {
            return format!("Work kept {age}");
        };
        let points: usize = project.objects.iter().map(|o| o.marks.len()).sum();
        let points = match points {
            0 if has_other_work(project) => "no points yet, but other work".into(),
            0 => "no points yet".into(),
            1 => "1 point".into(),
            many => format!("{many} points"),
        };
        format!("“{}”, {points}, {age}", project.clip.name)
    }
}

/// Whether anything is set but the points: a length, a tape, or whatever else there is.
fn has_other_work(project: &Project) -> bool {
    let untouched = Project {
        objects: project.objects.clone(),
        pictures: project.pictures.clone(),
        ..Project::new(project.clip.clone())
    };
    *project != untouched
}

fn age(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    let (count, unit) = match minutes {
        0 => return "less than a minute ago".into(),
        1..60 => (minutes, "minute"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{s} ago")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{project, tracked};
    use tracker_core::calibration::Scale;
    use tracker_core::geom::Point;

    #[test]
    fn the_line_says_which_work_it_is() {
        let time = SystemTime::UNIX_EPOCH;
        let mut work = project();
        let title = |work: &Project, seconds| {
            let work = Ok(Box::new(work.clone()));
            let one = LeftBehind { id: 0, time, work };
            one.title(time + Duration::from_secs(seconds))
        };
        assert_eq!(
            title(&work, 59),
            "“clip.mp4”, no points yet, less than a minute ago"
        );
        work.objects = vec![tracker_core::project::TrackedObject::new("Ball")];
        for (points, seconds, end) in [
            (1, 60, "1 point, 1 minute ago"),
            (2, 3599, "2 points, 59 minutes ago"),
            (3, 3600, "3 points, 1 hour ago"),
            (4, 86_400, "4 points, 1 day ago"),
            (5, 200_000, "5 points, 2 days ago"),
        ] {
            work.put(0, points, tracked(points, 0, 0));
            assert_eq!(title(&work, seconds), format!("“clip.mp4”, {end}"));
        }
        // All of them count, or work on the second one would seem lost.
        work.objects
            .push(tracker_core::project::TrackedObject::new("Red"));
        for point in 0..4 {
            work.put(1, point, tracked(point, 0, 0));
        }
        assert_eq!(
            title(&work, 0),
            "“clip.mp4”, 9 points, less than a minute ago"
        );
    }

    #[test]
    fn work_without_points_does_not_look_empty() {
        let length: fn(&mut Project) = |work| {
            work.calibration.scale = Some(Scale::Line {
                a: Point::new(10.0, 10.0),
                b: Point::new(60.0, 10.0),
                length: 1.5,
            });
        };
        let tape: fn(&mut Project) = |work| work.set_part("tape", &vec![1.5]).unwrap();
        let slow_motion: fn(&mut Project) = |work| work.filmed_at = Some(240.0);
        for change in [length, tape, slow_motion] {
            let mut work = project();
            change(&mut work);
            let one = LeftBehind {
                id: 0,
                time: SystemTime::UNIX_EPOCH,
                work: Ok(Box::new(work)),
            };
            assert_eq!(
                one.title(one.time),
                "“clip.mp4”, no points yet, but other work, less than a minute ago"
            );
        }
    }

    #[test]
    fn a_clock_that_was_put_back_does_no_harm() {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(900);
        let work = Err(Unreadable {
            why: "It is damaged.".into(),
            for_good: true,
        });
        let one = LeftBehind { id: 0, time, work };
        let title = one.title(SystemTime::UNIX_EPOCH);
        assert_eq!(title, "Work kept less than a minute ago");
    }
}
