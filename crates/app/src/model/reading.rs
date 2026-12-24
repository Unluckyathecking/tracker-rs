//! What a part of the graph says: its gradient, the area under it and its average.

use super::graph::{Graph, Kind, quantity};
use super::words::{tidy_unit, told};
use super::{End, Session};
use tracker_core::analysis::{Quantity, unit};
use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::Measured;
use tracker_core::project::FitChoice;
use tracker_core::stats::{Reading, area, change, summarise};

/// From one point of the graph to another, by their frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub first: usize,
    pub last: usize,
}

/// One thing that the part says.
#[derive(Clone, Debug, PartialEq)]
pub struct PartNumber {
    pub name: &'static str,
    /// With its uncertainty and unit, or `not known`.
    pub value: String,
    /// What it means here, or why it is not known.
    pub about: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartReading {
    /// Such as `0.10 s to 0.45 s, 22 points`.
    pub stretch: String,
    pub numbers: Vec<PartNumber>,
    /// What to know before trusting them.
    pub notes: Vec<String>,
}

impl Part {
    /// Between two frames, in either order.
    pub fn between(a: usize, b: usize) -> Self {
        Self {
            first: a.min(b),
            last: a.max(b),
        }
    }

    /// The whole graph.
    pub fn whole(graph: &Graph) -> Option<Self> {
        let (first, last) = (graph.dots.first()?, graph.dots.last()?);
        Some(Self::between(first.frame, last.frame))
    }

    /// As much of it as the graph has points for. A velocity needs more of them than a
    /// position, so graphs do not all start and end in the same frame.
    pub fn on(self, graph: &Graph) -> Option<Self> {
        let is_in = |frame: usize| (self.first..=self.last).contains(&frame);
        let mut frames = graph.dots.iter().map(|dot| dot.frame);
        let first = frames.clone().find(|frame| is_in(*frame))?;
        let last = frames.rfind(|frame| is_in(*frame))?;
        Some(Self { first, last })
    }

    /// With one end in another frame, but never past the other end.
    pub fn moved(self, end: End, frame: usize) -> Self {
        match end {
            End::First => Self {
                first: frame.min(self.last),
                ..self
            },
            End::Second => Self {
                last: frame.max(self.first),
                ..self
            },
        }
    }
}

impl Graph {
    /// The frame of the point nearest to a time.
    pub fn nearest(&self, time: f64) -> Option<usize> {
        let away = |t: f64| (t - time).abs();
        let nearest = |a: &&super::Dot, b: &&super::Dot| away(a.time).total_cmp(&away(b.time));
        Some(self.dots.iter().min_by(nearest)?.frame)
    }

    /// The frame this many points on, or the last there is.
    pub fn along(&self, frame: usize, by: isize) -> Option<usize> {
        let at = self.dots.iter().position(|dot| dot.frame == frame)?;
        let to = at.saturating_add_signed(by).min(self.dots.len() - 1);
        Some(self.dots[to].frame)
    }

    /// When the point in this frame is.
    pub fn time_of(&self, frame: usize) -> Option<f64> {
        let dot = self.dots.iter().find(|dot| dot.frame == frame)?;
        Some(dot.time)
    }
}

impl Session {
    /// Read a part of the graph on show, or say why it cannot be read.
    pub fn read(&self, part: Part) -> Result<PartReading, String> {
        const FEWEST: usize = 3;
        let analysis = self.analysis();
        let quantity = quantity(self.kind(), self.way());
        let is_in = |frame| (part.first..=part.last).contains(&frame);
        let rows = analysis.rows.iter();
        let rows = rows.filter(|row| is_in(row.frame) && quantity.of(&row.state).is_some());
        let rows: Vec<_> = rows.collect();
        let [first, .., last] = rows[..] else {
            return Err(too_few(FEWEST));
        };
        if rows.len() < FEWEST {
            return Err(too_few(FEWEST));
        }
        let (from, to) = (first.state.time, last.state.time);
        let (times, readings) = analysis.readings(quantity);
        let both = times.into_iter().zip(readings);
        let (times, readings): (Vec<f64>, Vec<Reading>) =
            both.filter(|(t, _)| (from..=to).contains(t)).unzip();

        let (gradient, of_line) = self.gradient_of((first.video_time, last.video_time));
        let total = self.total(&times, &readings)?;
        // What is wrong with the object is wrong with every number, so it comes first.
        let mut notes: Vec<String> = analysis.doubts.iter().map(ToString::to_string).collect();
        notes.extend(of_line);
        notes.extend(total.note);
        let mut numbers = vec![gradient, total.area, total.mean];
        numbers.extend(self.extremes(&readings)?);
        if total.is_rough && rows.iter().any(|row| row.run.is_some()) {
            notes.push(
                "Tracked points can be off together, and nobody can see by how much. The ± of \
                 the area and the mean allow for that, so they may be much wider than they need \
                 be."
                .into(),
            );
        }
        notes.push(analysis.about_uncertainties());
        let (start, end) = (self.clock(first.frame), self.clock(last.frame));
        Ok(PartReading {
            stretch: format!("{start} to {end}, {} points", rows.len()),
            numbers,
            notes,
        })
    }

    /// Of a straight line through the part. Neighbouring speeds are worked out from the same
    /// points, so for a velocity it comes from the places: as steady an acceleration as
    /// makes a velocity graph straight makes a parabola of them.
    fn gradient_of(&self, between: (f64, f64)) -> (PartNumber, Vec<String>) {
        let number = |value, about: &str| PartNumber {
            name: "Gradient",
            value,
            about: about.into(),
        };
        let unknown = |why: &str| (number("not known".into(), why), Vec::new());
        let (model, which, seconds, about) = match self.kind() {
            Kind::Position => (Model::Line, 1, -1, "The velocity, if it was steady."),
            Kind::Velocity => (
                Model::Parabola,
                2,
                -2,
                "The acceleration, if it was steady. It comes from the positions, as neighbouring \
                 speeds share points.",
            ),
            Kind::Acceleration => {
                return unknown("It is only worked out for a position or a velocity.");
            }
        };
        let Some(axis) = self.way().axis() else {
            return unknown("Choose across or up. A size has no steady gradient of its own.");
        };
        let between = Some(between);
        let choice = FitChoice {
            axis,
            model,
            between,
        };
        let (fit, mut notes) = match self.analysis().fit_with_notes(choice) {
            Ok(found) => found,
            Err(why) => return unknown(&why.to_string()),
        };
        if fit.doubts.contains(&Doubt::Misses) {
            return unknown("This part is not straight. Choose a shorter one.");
        }
        let worth = |doubt: &&Doubt| !doubt.is_about_object() && doubt.is_worth_saying(&fit.doubts);
        notes.extend(fit.doubts.iter().filter(worth).map(ToString::to_string));
        let unit = tidy_unit(&unit(&self.analysis().unit, 1, seconds));
        (number(told(fit.parameters[which], &unit), about), notes)
    }

    /// The area under the part, and the mean.
    fn total(&self, times: &[f64], readings: &[Reading]) -> Result<Total, String> {
        let (from, to) = (times[0], times[times.len() - 1]);
        let seconds = to - from;
        if let Some((of, about)) = whose_change(quantity(self.kind(), self.way())) {
            // Adding up every speed would add up all their errors too. The two ends say the
            // same, with a much smaller ±.
            let (times, ends) = self.analysis().readings(of);
            let at = |time: f64| Some(&ends[times.iter().position(|t| *t == time)?]);
            let (Some(first), Some(last)) = (at(from), at(to)) else {
                return Err("There is no value at one of the ends. Choose another part.".into());
            };
            let area = change(first, last).measured();
            let mean = Measured::new(area.value / seconds, area.sigma / seconds);
            return Ok(Total {
                area: self.number("Area", area, 1, about),
                mean: self.number("Mean", mean, 0, "The area divided by the time."),
                note: None,
                is_rough: false,
            });
        }
        let under = area(times, readings, from, to).map_err(|why| why.to_string())?;
        let mean = summarise(readings).map_err(|why| why.to_string())?.mean;
        let area = match (self.kind(), self.way()) {
            (Kind::Acceleration, _) => PartNumber {
                name: "Area",
                value: "not known".into(),
                about: "Choose across or up. Under the size of an acceleration it means nothing."
                    .into(),
            },
            (Kind::Velocity, _) => {
                let about = "How far it went along its path.";
                self.number("Area", under.reading.measured(), 1, about)
            }
            (Kind::Position, _) => {
                let about = "Between the graph and the time axis.";
                self.number("Area", under.reading.measured(), 1, about)
            }
        };
        Ok(Total {
            area,
            mean: self.number("Mean", mean.measured(), 0, "Every point counts the same."),
            note: under.note.map(|note| note.to_string()),
            is_rough: true,
        })
    }

    fn extremes(&self, readings: &[Reading]) -> Result<[PartNumber; 2], String> {
        let found = summarise(readings).map_err(|why| why.to_string())?;
        let all = [("Lowest", found.minimum), ("Highest", found.maximum)];
        let about = "Of the points themselves.";
        Ok(all.map(|(name, reading)| self.number(name, reading.measured(), 0, about)))
    }

    /// In the unit of the graph, times this many seconds.
    fn number(&self, name: &'static str, value: Measured, seconds: i32, about: &str) -> PartNumber {
        let own = match self.kind() {
            Kind::Position => 0,
            Kind::Velocity => -1,
            Kind::Acceleration => -2,
        };
        let unit = tidy_unit(&unit(&self.analysis().unit, 1, own + seconds));
        PartNumber {
            name,
            value: told(value, &unit),
            about: about.into(),
        }
    }
}

/// The area under a part of the graph, and its mean.
struct Total {
    area: PartNumber,
    mean: PartNumber,
    note: Option<String>,
    /// Added up from all the points, with an uncertainty that can be far too wide.
    is_rough: bool,
}

/// What the area under a quantity is the change of, and how to say so.
fn whose_change(quantity: Quantity) -> Option<(Quantity, &'static str)> {
    const MOVED: &str = "How far it moved, from its positions at both ends. Below the axis \
                         counts as negative.";
    const FASTER: &str = "How much the velocity changed, from the velocities at both ends.";
    match quantity {
        Quantity::Vx => Some((Quantity::X, MOVED)),
        Quantity::Vy => Some((Quantity::Y, MOVED)),
        Quantity::Ax => Some((Quantity::Vx, FASTER)),
        Quantity::Ay => Some((Quantity::Vy, FASTER)),
        _ => None,
    }
}

fn too_few(least: usize) -> String {
    format!("Choose a part with at least {least} points.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::graph::Way;
    use crate::model::testing::{FRAMES, RATE, opened, tracked};
    use tracker_core::calibration::Scale;
    use tracker_core::geom::Point;
    use tracker_core::project::{Mark, TrackedObject};

    /// Thrown upwards at 5 m/s, and along at 1.5 m/s, without any error.
    fn thrown(kind: Kind, way: Way) -> Session {
        thrown_from(kind, way, |frame| tracked(frame, 0, 0))
    }

    fn thrown_from(kind: Kind, way: Way, mark: fn(usize) -> Mark) -> Session {
        let mut opened = opened();
        let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        opened.project.calibration.scale = Some(Scale::Line { a, b, length: 2.0 });
        opened.project.calibration.unit = "m".into();
        let mut object = TrackedObject::new("Ball");
        let marks = (0..FRAMES).map(|frame| (frame, mark(frame)));
        object.marks.extend(marks);
        opened.project.objects.push(object);
        let mut session = Session::new(opened);
        session.draw(kind, way);
        session
    }

    fn height(frame: usize) -> f64 {
        let t = frame as f64 / RATE;
        5.0 * t - 0.5 * 9.81 * t * t
    }

    /// What it says, which must have an uncertainty that holds the truth.
    fn check(session: &Session, part: Part, name: &str, truth: f64, unit: &str) {
        let read = session.read(part).unwrap();
        let number = read.numbers.iter().find(|n| n.name == name).unwrap();
        let text = number.value.replace('−', "-");
        let (value, rest) = text.split_once(" ± ").unwrap_or_else(|| panic!("{text}"));
        let (half, its_unit) = rest.split_once(' ').unwrap();
        let [value, half]: [f64; 2] = [value, half].map(|n| n.parse().unwrap());
        assert!(
            (value - truth).abs() <= half,
            "{name}: {text} and not {truth}"
        );
        assert_eq!(its_unit, unit, "{name}");
    }

    #[test]
    fn a_part_of_a_velocity_gives_the_acceleration_and_how_far_it_moved() {
        let session = thrown(Kind::Velocity, Way::Up);
        let part = Part::between(40, 10);
        check(&session, part, "Gradient", -9.81, "m s⁻²");
        check(&session, part, "Area", height(40) - height(10), "m");
        let middle = 5.0 - 9.81 * 25.0 / RATE;
        check(&session, part, "Mean", middle, "m s⁻¹");
        check(&session, part, "Highest", 5.0 - 9.81 * 10.0 / RATE, "m s⁻¹");
        check(&session, part, "Lowest", 5.0 - 9.81 * 40.0 / RATE, "m s⁻¹");
        let read = session.read(part).unwrap();
        assert!(read.stretch.ends_with(", 31 points"), "{}", read.stretch);
    }

    #[test]
    fn only_a_straight_part_of_a_position_has_a_gradient() {
        let part = Part::between(5, 45);
        check(
            &thrown(Kind::Position, Way::Across),
            part,
            "Gradient",
            1.5,
            "m s⁻¹",
        );
        let up = thrown(Kind::Position, Way::Up);
        let gradient = &up.read(part).unwrap().numbers[0];
        assert_eq!(gradient.value, "not known");
        assert!(gradient.about.contains("not straight"), "{gradient:?}");
        let mean = (5..=45).map(height).sum::<f64>() / 41.0;
        check(&up, part, "Mean", mean, "m");
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        for (kind, way) in [
            (Kind::Velocity, Way::Overall),
            (Kind::Acceleration, Way::Up),
            (Kind::Acceleration, Way::Overall),
        ] {
            let read = thrown(kind, way).read(Part::between(5, 45)).unwrap();
            assert_eq!(read.numbers[0].value, "not known", "{kind:?} {way:?}");
            assert!(read.numbers[0].about.ends_with('.'));
            // Nor does the area under the size of an acceleration mean anything.
            let known = if way == Way::Overall && kind == Kind::Acceleration {
                2
            } else {
                1
            };
            let others = &read.numbers[known..];
            assert!(others.iter().all(|n| n.value.contains('±')), "{others:?}");
        }
        let session = thrown(Kind::Position, Way::Up);
        for part in [
            Part::between(5, 6),
            Part::between(5, 5),
            Part::between(200, 300),
        ] {
            assert_eq!(session.read(part), Err(too_few(3)));
        }
    }

    #[test]
    fn an_object_that_hardly_moved_is_said_once_and_first() {
        let doubt = Doubt::HardlyMoved.to_string();
        for (kind, way) in [(Kind::Position, Way::Up), (Kind::Acceleration, Way::Up)] {
            let part = Part::between(5, 45);
            let moving = thrown(kind, way).read(part).unwrap();
            assert!(!moving.notes.contains(&doubt));
            let still = thrown_from(kind, way, |frame| Mark {
                pixel: tracked(0, 0, 0).pixel,
                ..tracked(frame, 0, 0)
            });
            let notes = still.read(part).unwrap().notes;
            assert_eq!(notes[0], doubt, "{kind:?}");
            assert!(!notes[1..].contains(&doubt), "{notes:?}");
        }
    }

    #[test]
    fn the_ends_of_a_part_stay_on_points_and_in_order() {
        let session = thrown(Kind::Position, Way::Up);
        let graph = session.graph();
        let whole = Part::whole(&graph).unwrap();
        assert_eq!(whole, Part::between(0, FRAMES - 1));
        assert_eq!(
            Part::between(50, 500).on(&graph),
            Some(Part::between(50, 59))
        );
        assert_eq!(Part::between(400, 500).on(&graph), None);
        let part = Part::between(10, 20);
        assert_eq!(part.moved(End::First, 40), Part::between(20, 20));
        assert_eq!(part.moved(End::Second, 5), Part::between(10, 10));
        assert_eq!(graph.nearest(12.3 / RATE), Some(12));
        assert_eq!(graph.along(0, -5), Some(0));
        assert_eq!(graph.along(55, 50), Some(59));
    }
}
