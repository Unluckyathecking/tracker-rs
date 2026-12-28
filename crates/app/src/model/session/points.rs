//! What can be done to points by their frames, as the table lists them: a note, a place that
//! is typed, and changes to several points at once. Each is one step to undo.

use super::tools::WAIT;
use super::{Session, Step};
use crate::model::number::read_number;
use crate::model::tidy_unit;
use std::collections::BTreeSet;
use tracker_core::analysis::Quantity;
use tracker_core::calibration::{Mapping, is_in_view};
use tracker_core::geom::{Cov2, Point};
use tracker_core::notation::written;
use tracker_core::project::{Mark, Project};
use tracker_core::table::Value;

/// What stands after ± is half of an interval that holds 95 % of the errors, as in the table.
const WIDE: f64 = 1.96;

/// How far outside the picture a typed place may come out, in pixels. The numbers of one on
/// its edge are rounded on the screen.
const ROUNDED: f64 = 0.5;

/// What a place is typed as: x, y and ±, in the unit and along the axes of the project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placing {
    pub x: String,
    pub y: String,
    pub half: String,
}

/// What there is among some frames of the object chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Among {
    pub points: usize,
    /// How many of those are left out of the results.
    pub left_out: usize,
}

/// Why a typed place cannot be used.
enum Unfit {
    Outside,
    /// Nothing in the picture lies there, or the program cannot tell where it is.
    Nowhere,
}

impl Session {
    /// What the user wrote about a frame.
    pub fn note(&self, frame: usize) -> Option<&str> {
        let note = self.project().notes.get(&frame)?;
        Some(&note.text)
    }

    /// Write a note about a frame, or take it away if the text is empty.
    pub fn write_note(&mut self, frame: usize, text: &str) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        if self.note(frame).unwrap_or_default() == text.trim() {
            return Ok(());
        }
        let time = self.clip.time(frame);
        let mut noted = self.project().clone();
        noted.write_note(frame, time, text)?;
        self.edit("note", |p| *p = noted);
        Ok(())
    }

    /// Where the point in a frame is, to begin typing with. A ± is there only if a larger one
    /// than that of a hand was given to the point, as that of a hand is not the same
    /// everywhere: see [`Self::hand_at`].
    pub fn placing(&self, frame: usize) -> Placing {
        let Ok(mapping) = self.project().mapping() else {
            return Placing::default();
        };
        let Some(mark) = self.object().marks.get(&frame) else {
            return Placing::default();
        };
        let least = self.half_of_hand(&mapping, mark.pixel);
        let own = half(mapping.covariance(mark.pixel, mark.cov));
        let is_own = mark.run.is_none() && own > 1.01 * least;
        let half = if is_own { own } else { least };
        let place = mapping.to_world(mark.pixel);
        // One digit more than the error, so that typing the same again moves nothing.
        let text = |number: f64| plain(number, places_for(half) + 1);
        Placing {
            x: text(place.x),
            y: text(place.y),
            half: if is_own {
                rounded_up(half)
            } else {
                String::new()
            },
        }
    }

    /// The ± of a hand at the place typed, which it gets if no other is typed.
    pub fn hand_at(&self, typed: &Placing) -> Option<String> {
        let mapping = self.project().mapping().ok()?;
        let unit = self.project().calibration.unit();
        let x = read_number(&typed.x, "x", unit).ok()?;
        let y = read_number(&typed.y, "y", unit).ok()?;
        let pixel = self.pixel_of(&mapping, Point::new(x, y)).ok()?;
        Some(rounded_up(self.half_of_hand(&mapping, pixel)))
    }

    /// Put the object at a typed place in a frame. Says what came of it, or what is
    /// wrong with what was typed.
    pub fn place_as_typed(&mut self, frame: usize, typed: &Placing) -> Result<String, String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        if !self.uses(frame) {
            return Err(format!("Frame {frame} is not in the part you use."));
        }
        let mapping = self.project().mapping().map_err(|why| why.to_string())?;
        let unit = self.project().calibration.unit().to_owned();
        let shown_unit = tidy_unit(&unit);
        let world = Point::new(
            read_number(&typed.x, "x", &unit)?,
            read_number(&typed.y, "y", &unit)?,
        );
        let pixel = match self.pixel_of(&mapping, world) {
            Ok(pixel) => pixel,
            Err(why) => return Err(self.told_unfit(&mapping, &why, &shown_unit)),
        };
        let least = self.half_of_hand(&mapping, pixel);
        let wanted = match typed.half.trim() {
            "" => least,
            text => read_number(text, "±", &unit)?,
        };
        if wanted < 0.0 {
            return Err("± cannot be below zero.".into());
        }
        let is_raised = wanted < 0.99 * least;
        let radius = self.radius_near(frame);
        let before = self.object().marks.get(&frame);
        let (is_new, time) = (
            before.is_none(),
            before.map_or(self.clip.time(frame), |mark| mark.time),
        );
        let mut mark = Mark::by_hand(time, pixel, radius);
        if wanted > least {
            mark.cov = in_pixels(&mapping, world, wanted);
            let width = self.clip.width.max(self.clip.height) as f64;
            let is_possible = 2.0 * WIDE * mark.cov.sigma_max() < width;
            if !is_possible {
                return Err("± is wider than the picture. Type a smaller one.".into());
            }
        }
        let object = self.object;
        let zero_stays = self.change_points("typing a position", |p| p.put(object, frame, mark))?;
        self.found_nothing = false;
        if is_new {
            self.trouble = None;
            self.step = Step::Graph;
        }
        let mut told = format!("The point at frame {frame} now counts as placed by hand.");
        if is_raised {
            let least = rounded_up(least);
            told += &format!(
                " Its ± is {least} {shown_unit}, as nobody places a point better than that here."
            );
        }
        told += zero_stays;
        if self.object().left_out.contains(&frame) {
            told += " It is still left out of the results.";
        }
        let meant = wanted.max(least);
        told += &self.other_error(frame, meant).unwrap_or_default();
        Ok(told)
    }

    /// What there is in these frames. Frames without a point count for nothing.
    pub fn among(&self, frames: &BTreeSet<usize>) -> Among {
        let object = self.object();
        let points = self.with_points(frames);
        let left_out = |frame: &&usize| object.left_out.contains(frame);
        Among {
            points: points.len(),
            left_out: points.iter().filter(left_out).count(),
        }
    }

    /// Delete the points in these frames. Returns how many there were.
    pub fn delete_points(&mut self, frames: &BTreeSet<usize>) -> usize {
        let gone = self.with_points(frames);
        if !self.is_settled() || gone.is_empty() {
            return 0;
        }
        let object = self.object;
        self.edit("deleting points", |p| {
            let object = &mut p.objects[object];
            for frame in &gone {
                object.take_away(*frame);
                // Or one put here later would not count, and nobody would know why.
                object.left_out.remove(frame);
            }
        });
        if !self.is_done(Step::Object) {
            self.step = Step::Object;
        }
        gone.len()
    }

    /// Leave the points in these frames out of the results, or take them back in. Returns
    /// how many changed.
    pub fn leave_out(&mut self, frames: &BTreeSet<usize>, is_out: bool) -> usize {
        let mut changed = self.with_points(frames);
        changed.retain(|frame| self.object().left_out.contains(frame) != is_out);
        if !self.is_settled() || changed.is_empty() {
            return 0;
        }
        let object = self.object;
        let label = match is_out {
            true => "leaving out points",
            false => "taking back points",
        };
        self.edit(label, |p| {
            let left_out = &mut p.objects[object].left_out;
            for &frame in &changed {
                if is_out {
                    left_out.insert(frame);
                } else {
                    left_out.remove(&frame);
                }
            }
        });
        changed.len()
    }

    /// Move the points in these frames by one amount, typed in the unit and along the axes of
    /// the project. Either all of them move or none. Says what came of it, or why not.
    pub fn shift_points(
        &mut self,
        frames: &BTreeSet<usize>,
        [x, y]: [&str; 2],
    ) -> Result<String, String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        let frames = self.with_points(frames);
        let mapping = self.project().mapping().map_err(|why| why.to_string())?;
        let unit = self.project().calibration.unit().to_owned();
        let by = Point::new(read_number(x, "x", &unit)?, read_number(y, "y", &unit)?);
        if frames.is_empty() {
            return Err("There is no point in these rows.".into());
        }
        if by == Point::default() {
            return Err("Type how far to move them. Both are 0 now.".into());
        }
        let click = self.project().calibration.click_error();
        let marks = &self.object().marks;
        let moved = frames.iter().map(|frame| {
            let mark = &marks[frame];
            let to = mapping.to_world(mark.pixel) + by;
            let pixel = match is_in_view(&mapping, mark.pixel) {
                true => self.pixel_of(&mapping, to).ok()?,
                false => return None,
            };
            let mut moved = Mark::by_hand(mark.time, pixel, mark.radius);
            // Never better than a hand, and no better than it was.
            if mark.cov.sigma_max() > click {
                moved.cov = mark.cov;
            }
            Some((*frame, moved))
        });
        let moved: Vec<Option<(usize, Mark)>> = moved.collect();
        let lost = moved.iter().filter(|mark| mark.is_none()).count();
        if lost > 0 {
            let who = match (lost, frames.len()) {
                (_, 1) => "The point".to_owned(),
                (lost, all) if lost == all => "All of them".to_owned(),
                (lost, all) => format!("{lost} of {all} points"),
            };
            return Err(format!(
                "Nothing was moved. {who} would be outside the picture."
            ));
        }
        let object = self.object;
        let zero_stays = self.change_points("moving points", |p| {
            p.move_together(object, moved.into_iter().flatten());
        })?;
        let mut told = match frames.len() {
            1 => "1 point was moved. It now counts as placed by hand.".to_owned(),
            n => format!("{n} points were moved. They now count as placed by hand."),
        };
        let to_check = self.to_check();
        if to_check.iter().any(|frame| frames.contains(frame)) {
            // Nobody has looked at each of them.
            told += " Those that were to be checked still are.";
        }
        told += zero_stays;
        Ok(told)
    }

    /// Those of the frames in which the object chosen has a point.
    fn with_points(&self, frames: &BTreeSet<usize>) -> BTreeSet<usize> {
        let marks = &self.object().marks;
        let frames = frames.iter().filter(|frame| marks.contains_key(frame));
        frames.copied().collect()
    }

    /// Change points to places that were typed along the axes. If zero went by one of them, it
    /// stays where it is, in place and in time, as the numbers would not be those typed
    /// otherwise, and those of all others would change. Returns what to say about that.
    fn change_points(
        &mut self,
        label: &'static str,
        change: impl FnOnce(&mut Project),
    ) -> Result<&'static str, String> {
        let zero = self.project().zero();
        // Before there is any point, no time counts from one.
        let objects = self.project().objects.iter();
        let has_times = objects.flat_map(|object| object.marks.keys()).count() > 0;
        let mut changed = self.project().clone();
        change(&mut changed);
        let now = changed.zero();
        let (place, time) = (now.place != zero.place, now.time != zero.time && has_times);
        if place {
            changed.calibration.origin = Some(zero.place);
        }
        if time {
            changed.time_origin = Some(zero.time);
        }
        changed.mapping().map_err(|why| why.to_string())?;
        self.pause();
        self.edit(label, |p| *p = changed);
        Ok(match (place, time) {
            (false, false) => "",
            (true, false) => " Zero stays where it was.",
            (false, true) => " Time still counts from the same moment.",
            (true, true) => " Zero stays where it was, in place and in time.",
        })
    }

    fn middle(&self) -> Point {
        Point::new(self.clip.width as f64, self.clip.height as f64) * 0.5
    }

    /// The ± of a place put by hand.
    fn half_of_hand(&self, mapping: &Mapping, at: Point) -> f64 {
        let click = self.project().calibration.click_error();
        half(mapping.covariance(at, Cov2::round(click)))
    }

    fn pixel_of(&self, mapping: &Mapping, world: Point) -> Result<Point, Unfit> {
        let pixel = mapping.to_pixel(world);
        if !pixel.is_finite() {
            return Err(Unfit::Nowhere);
        }
        let inside = self.inside(pixel);
        if inside.distance(pixel) > ROUNDED {
            return Err(Unfit::Outside);
        }
        // Behind a tilted camera, or where the lens cannot be worked backwards.
        let back = mapping.to_world(pixel).distance(world);
        let is_there = back < 0.1 * self.half_of_hand(mapping, pixel);
        if is_there && is_in_view(mapping, inside) {
            Ok(inside)
        } else {
            Err(Unfit::Nowhere)
        }
    }

    fn told_unfit(&self, mapping: &Mapping, why: &Unfit, unit: &str) -> String {
        let (w, h) = (self.clip.width as f64, self.clip.height as f64);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| Point::new(x, y));
        let is_seen = corners.iter().all(|corner| is_in_view(mapping, *corner));
        if matches!(why, Unfit::Nowhere) || !is_seen {
            return "That is not in the picture.".into();
        }
        let places = places_for(self.half_of_hand(mapping, self.middle()));
        let corners = corners.map(|corner| mapping.to_world(corner));
        let range = |of: fn(&Point) -> f64| {
            let numbers = || corners.iter().map(of);
            let least = numbers().fold(f64::INFINITY, f64::min);
            let most = numbers().fold(f64::NEG_INFINITY, f64::max);
            let text = |number| plain(number, places.saturating_sub(1)).replace('-', "−");
            format!("{} to {}", text(least), text(most))
        };
        format!(
            "That is outside the picture. It shows x from {} {unit} and y from {} {unit}.",
            range(|p| p.x),
            range(|p| p.y)
        )
    }

    /// What to say if the table has another ± at a point than the one that was meant.
    fn other_error(&self, frame: usize, meant: f64) -> Option<String> {
        let analysis = self.analysis();
        let row = analysis.rows.iter().find(|row| row.frame == frame)?;
        let half = |quantity| {
            let value = Value::measured(analysis.value(row, quantity)?)?;
            value.half()
        };
        let most = half(Quantity::X)?.max(half(Quantity::Y)?);
        ((most - meant).abs() > 0.1 * meant).then(|| {
            " The table may show another ±, as that also allows for zero and for how much your \
             points scatter."
                .into()
        })
    }
}

/// The larger of the two along the axes.
fn half(cov: Cov2) -> f64 {
    WIDE * cov.sigma_x().max(cov.sigma_y())
}

/// This ± in every direction of the axes, as an error in pixels.
fn in_pixels(mapping: &Mapping, world: Point, half: f64) -> Cov2 {
    let h = 0.01 * half;
    let slope = |step: Point| {
        let change = mapping.to_pixel(world + step) - mapping.to_pixel(world - step);
        change * (0.5 / h)
    };
    let (dx, dy) = (slope(Point::new(h, 0.0)), slope(Point::new(0.0, h)));
    Cov2::round(half / WIDE).through([[dx.x, dy.x], [dx.y, dy.y]])
}

/// Decimal places that show two digits of an error.
fn places_for(half: f64) -> usize {
    if half.is_finite() && half > 0.0 {
        (1.0 - half.log10().floor()).clamp(0.0, 20.0) as usize
    } else {
        0
    }
}

/// With the decimal sign that was chosen.
fn plain(number: f64, places: usize) -> String {
    let text = format!("{number:.places$}");
    // A place just left of zero is no other than zero.
    let is_zero = text.trim_start_matches('-').parse() == Ok(0.0);
    if is_zero { "0".into() } else { written(&text) }
}

/// An error with two digits, and never smaller than it is.
fn rounded_up(half: f64) -> String {
    let places = places_for(half);
    let one = 10f64.powi(places as i32);
    plain((half * one - 1e-6).ceil() / one, places)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{FRAMES, followed, opened, place, tracked};
    use tracker_core::calibration::Scale;
    use tracker_core::project::{ClipRange, TrackedObject};

    /// A throw with these frames tracked, 100 pixels to the metre, and zero at its first.
    fn throw(names: &[&str]) -> Session {
        let mut opened = opened();
        let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 200.0));
        opened.project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
        opened.project.calibration.unit = "m".into();
        for name in names {
            let mut object = TrackedObject::new(*name);
            let marks = (0..20).map(|frame| (frame, tracked(frame, 0, 0)));
            object.marks.extend(marks);
            opened.project.objects.push(object);
        }
        Session::new(opened)
    }

    fn typed(x: &str, y: &str, half: &str) -> Placing {
        Placing {
            x: x.into(),
            y: y.into(),
            half: half.into(),
        }
    }

    fn frames(of: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
        of.into_iter().collect()
    }

    /// Where the table says that a point is, with its ±.
    fn shown(session: &Session, frame: usize) -> [(f64, f64); 2] {
        let analysis = session.analysis();
        let row = analysis.rows.iter().find(|row| row.frame == frame).unwrap();
        [Quantity::X, Quantity::Y].map(|quantity| {
            let value = analysis.value(row, quantity).unwrap();
            (value.value, WIDE * value.sigma)
        })
    }

    #[test]
    fn a_typed_place_is_where_the_table_then_says_it_is() {
        let mut session = throw(&["Ball"]);
        session.show(7);
        let before = session.project().clone();
        let told = session.place_as_typed(session.frame(), &typed("0,3", "0.25 m", "0.05"));
        let told = told.unwrap();
        assert!(told.contains("frame 7") && told.contains("placed by hand"));
        let [x, y] = shown(&session, 7);
        assert!((x.0 - 0.3).abs() < 1e-9 && (y.0 - 0.25).abs() < 1e-9);
        // No smaller than was typed, and nothing like the error of tracking.
        assert!(x.1 >= 0.0499 && y.1 >= 0.0499, "{x:?} {y:?}");
        let mark = session.object().marks[&7];
        assert_eq!((mark.run, mark.time), (None, 7.0 / 60.0));
        assert!((mark.cov.sigma_x() - 5.0 / WIDE).abs() < 1e-6);
        assert!(session.analysis().rows[7].by_hand);
        assert!(!session.analysis().rows[6].by_hand);
        // One step to undo.
        session.undo();
        assert_eq!(session.project(), &before);
        session.redo();
        assert_eq!(session.object().marks[&7], mark);
    }

    #[test]
    fn a_hand_is_never_better_than_a_hand() {
        for half in ["0", "0.000001", ""] {
            let mut session = throw(&["Ball"]);
            session.show(7);
            let told = session.place_as_typed(session.frame(), &typed("0.3", "0.25", half));
            let told = told.unwrap();
            assert_eq!(
                told.contains("Its ± is 0.016 m"),
                !half.is_empty(),
                "{told}"
            );
            let click = session.project().calibration.click_error();
            assert!(session.object().marks[&7].cov.sigma_x() >= 0.5);
            assert!(shown(&session, 7)[0].1 >= WIDE * click / 100.0 - 1e-9);
        }
        let session = &mut throw(&["Ball"]);
        session.show(7);
        let all = [
            ("x", "1", "0.1", "x has to be a number"),
            ("1", "", "0.1", "y has to be a number"),
            ("1", "1 cm", "0.1", "y has to be in m"),
            ("1", "1", "-0.1", "below zero"),
            ("1", "1", "wide", "± has to be a number"),
            ("1", "1", "50", "wider than the picture"),
            ("99", "1", "0.1", "outside the picture"),
            ("0", "-9", "0.1", "It shows x from"),
            ("1e18", "1e18", "0.1", "picture"),
        ];
        let before = session.project().clone();
        for (x, y, half, why) in all {
            let told = session
                .place_as_typed(session.frame(), &typed(x, y, half))
                .unwrap_err();
            assert!(told.contains(why), "{x} {y} {half}: {told}");
        }
        assert_eq!(session.project(), &before);
    }

    /// What the form begins with is where the point is, so keeping it moves nothing that
    /// anybody could see.
    #[test]
    fn typing_the_same_again_moves_nothing() {
        let mut session = throw(&["Ball"]);
        for frame in [0, 7, 19] {
            session.show(frame);
            let start = session.placing(frame);
            let before = session.object().marks[&frame].pixel;
            assert!(
                session.place_as_typed(session.frame(), &start).is_ok(),
                "{start:?}"
            );
            let after = session.object().marks[&frame].pixel;
            assert!(after.distance(before) < 0.1, "{before:?} {after:?}");
            assert_eq!(session.placing(frame), start);
        }
        // A larger one that was typed comes back.
        session.show(7);
        let wide = typed("0.3", "0.25", "0.05");
        session.place_as_typed(session.frame(), &wide).unwrap();
        assert_eq!(session.placing(7).half, "0.050");
        // Without a point there is nothing to begin with.
        assert_eq!(session.placing(30), Placing::default());
        let at = typed("0.3", "0.25", "");
        assert_eq!(session.hand_at(&at).as_deref(), Some("0.016"));
        assert_eq!(session.hand_at(&typed("", "0.25", "")), None);
    }

    #[test]
    fn typing_the_first_point_leaves_zero_and_the_others_where_they_were() {
        let mut session = throw(&["Red", "Blue"]);
        let before: Vec<_> = [5, 9].map(|frame| shown(&session, frame)[0].0).into();
        session.show(0);
        let told = session
            .place_as_typed(session.frame(), &typed("0.1", "0", ""))
            .unwrap();
        assert!(told.contains("Zero stays"), "{told}");
        assert!((shown(&session, 0)[0].0 - 0.1).abs() < 1e-9);
        let after: Vec<_> = [5, 9].map(|frame| shown(&session, frame)[0].0).into();
        assert_eq!(before, after);
        session.undo();
        assert_eq!(session.project().calibration.origin, None);
        // The same for a shift, which would otherwise seem to move nothing.
        let told = session.shift_points(&frames(0..20), ["0.2", "0"]).unwrap();
        assert!(told.contains("20 points") && told.contains("Zero stays"));
        for (frame, before) in [(5, before[0]), (9, before[1])] {
            let now = shown(&session, frame)[0].0;
            assert!((now - before - 0.2).abs() < 1e-9);
        }
    }

    #[test]
    fn a_new_point_can_be_typed_but_only_in_the_part_used() {
        let mut session = throw(&["Ball"]);
        session.show(30);
        session
            .place_as_typed(session.frame(), &typed("0.5", "0.5", "0.1"))
            .unwrap();
        assert_eq!(session.object().marks[&30].time, 0.5);
        session.undo();
        assert!(!session.object().marks.contains_key(&30));
        session.edit("", |p| {
            p.range = Some(ClipRange {
                start: 0,
                end: 20,
                step: std::num::NonZeroUsize::MIN,
            });
        });
        session.show(30);
        let why = session.place_as_typed(session.frame(), &typed("0.5", "0.5", "0.1"));
        assert!(why.unwrap_err().contains("not in the part you use"));
    }

    /// Turned axes and a camera that was tilted: the numbers come back all the same.
    #[test]
    fn typed_places_come_back_through_any_scale() {
        let corners = [
            (100.0, 420.0),
            (540.0, 400.0),
            (430.0, 120.0),
            (180.0, 130.0),
        ];
        let tilted = Scale::Rectangle {
            corners: corners.map(|(x, y)| Point::new(x, y)),
            width: 2.0,
            height: 3.0,
        };
        for scale in [None, Some(tilted)] {
            let mut session = throw(&["Ball"]);
            session.edit("", |p| {
                p.calibration.angle = 0.3;
                if let Some(scale) = scale {
                    p.calibration.scale = Some(scale);
                }
            });
            session.show(7);
            let at = shown(&session, 7);
            let [x, y] = at.map(|(value, _)| format!("{:.4}", value + 0.05));
            session
                .place_as_typed(session.frame(), &typed(&x, &y, "0.2"))
                .unwrap();
            for (now, before) in shown(&session, 7).iter().zip(at) {
                assert!((now.0 - before.0 - 0.05).abs() < 1e-3, "{now:?} {before:?}");
                assert!(now.1 > 0.19, "{now:?}");
            }
            session.project().to_bytes().unwrap();
            // Far beyond the horizon there is nothing.
            assert!(
                session
                    .place_as_typed(session.frame(), &typed("-900", "9000", ""))
                    .is_err()
            );
        }
    }

    /// With a tilted camera the error of a hand is larger far away. What is offered near the
    /// camera must not count as typed for a place far from it.
    #[test]
    fn an_untouched_error_is_that_of_the_new_place() {
        let mut session = throw(&["Ball"]);
        let corners = [
            (100.0, 420.0),
            (540.0, 420.0),
            (380.0, 120.0),
            (260.0, 120.0),
        ];
        session.edit("", |p| {
            p.calibration.scale = Some(Scale::Rectangle {
                corners: corners.map(|(x, y)| Point::new(x, y)),
                width: 2.0,
                height: 6.0,
            });
        });
        let mapping = session.project().mapping().unwrap();
        let (near, far) = (Point::new(320.0, 410.0), Point::new(320.0, 130.0));
        for (from, to) in [(far, near), (near, far)] {
            session.edit("", |p| p.put(0, 7, Mark::by_hand(7.0 / 60.0, from, 12.0)));
            let mut form = session.placing(7);
            assert_eq!(form.half, "");
            let at = mapping.to_world(to);
            (form.x, form.y) = (format!("{:.6}", at.x), format!("{:.6}", at.y));
            session.place_as_typed(7, &form).unwrap();
            let mark = session.object().marks[&7];
            assert_eq!(mark, Mark::by_hand(mark.time, mark.pixel, 12.0));
        }
    }

    #[test]
    fn the_first_point_of_all_starts_the_time() {
        let mut session = throw(&["Ball"]);
        session.delete_points(&frames(0..20));
        let told = session.place_as_typed(10, &typed("0.5", "0.5", ""));
        assert!(!told.unwrap().contains("moment"));
        assert!(!session.has_own_time_zero());
    }

    #[test]
    fn several_points_go_out_and_come_back_in_one_step_each() {
        let mut session = throw(&["Red", "Blue"]);
        let before = session.project().clone();
        let some = frames([3, 4, 5, 9, 40]);
        let among = |points, left_out| Among { points, left_out };
        assert_eq!(session.among(&some), among(4, 0));
        assert_eq!(session.leave_out(&some, true), 4);
        assert_eq!(session.among(&some), among(4, 4));
        assert_eq!(session.leave_out(&some, true), 0);
        // Only the object chosen, and it is only out of the results.
        let [chosen, other] = &session.project().objects[..] else {
            panic!("two objects");
        };
        assert_eq!((chosen.left_out.len(), other.left_out.len()), (4, 0));
        assert_eq!(chosen.marks, before.objects[0].marks);
        assert_eq!(session.analysis().rows.len(), 16);
        assert_eq!(session.leave_out(&frames([4]), false), 1);
        assert_eq!(session.among(&some), among(4, 3));

        assert_eq!(session.delete_points(&some), 4);
        assert_eq!(session.object().marks.len(), 16);
        assert!(session.object().left_out.is_empty());
        for _ in 0..3 {
            session.undo();
        }
        assert_eq!(session.project(), &before);
        // Leaving out all of them still leaves a table.
        assert_eq!(session.leave_out(&frames(0..20), true), 20);
        assert_eq!(session.table().rows(), 20);
        session.undo();
        assert_eq!(session.delete_points(&frames(0..20)), 20);
        assert_eq!(session.step(), Step::Object);
        session.undo();
        assert_eq!(session.project(), &before);
    }

    #[test]
    fn a_shift_moves_all_or_none() {
        let mut session = throw(&["Ball"]);
        let before = session.project().clone();
        for (by, why) in [
            (["0", "0"], "Type how far"),
            (["", "1"], "x has to be a number"),
            (["1", "1 cm"], "y has to be in m"),
            (["-1.2", "0"], "of 20 points would be outside"),
            (["50", "0"], "All of them would be outside"),
        ] {
            let told = session.shift_points(&frames(0..20), by).unwrap_err();
            assert!(told.contains(why), "{told}");
        }
        assert_eq!(session.project(), &before);

        // One with a larger error than a hand keeps it.
        session.show(9);
        session
            .place_as_typed(session.frame(), &typed("0.3", "0.3", "0.1"))
            .unwrap();
        let own = session.object().marks[&9].cov;
        session
            .shift_points(&frames(5..10), ["0.1", "-0.2"])
            .unwrap();
        for frame in 5..9 {
            let mark = session.object().marks[&frame];
            let to = place(frame) + Point::new(10.0, 20.0);
            assert!(mark.pixel.distance(to) < 1e-6);
            assert_eq!(mark, Mark::by_hand(mark.time, mark.pixel, 12.0));
        }
        assert_eq!(session.object().marks[&9].cov, own);
        assert_eq!(session.object().marks[&4], before.objects[0].marks[&4]);
    }

    /// Nobody has looked at each of the places, so what may be wrong still says so.
    #[test]
    fn a_shift_does_not_settle_what_is_to_check() {
        let mut session = followed(30..40);
        let to_check = session.to_check();
        assert!(!to_check.is_empty());
        let some = frames(to_check.iter().copied().chain([0]));
        for _ in 0..2 {
            let told = session.shift_points(&some, ["1", "1"]).unwrap();
            assert!(told.contains("still are"), "{told}");
            assert_eq!(session.to_check(), to_check);
        }
        let row = |frame: usize| {
            let mut rows = session.analysis().rows.iter();
            *rows.find(|row| row.frame == frame).unwrap()
        };
        assert!(row(to_check[0]).by_hand && row(to_check[0]).to_check);
        assert!(row(0).by_hand && !row(0).to_check);
        let saved = session.project().to_bytes().unwrap();
        let again = Project::from_bytes(&saved).unwrap();
        assert_eq!(&again, session.project());
        session.leave_out(&some, true);
        session.leave_out(&some, false);
        assert_eq!(session.to_check(), to_check);
        // Looking at one and saying so settles it, and so does putting it by hand.
        session.show(to_check[0]);
        session.confirm();
        session.show(to_check[1]);
        let same = session.placing(to_check[1]);
        session.place_as_typed(session.frame(), &same).unwrap();
        assert_eq!(session.to_check(), to_check[2..]);
    }

    #[test]
    fn nothing_changes_while_tracking_goes_on() {
        let mut session = throw(&["Ball"]);
        session.show(30);
        session.track(30, crate::model::testing::circle(place(30)));
        assert!(!session.is_settled());
        let before = session.project().clone();
        let some = frames(0..5);
        assert!(session.write_note(3, "now").is_err());
        assert!(
            session
                .place_as_typed(session.frame(), &typed("0", "0", ""))
                .is_err()
        );
        assert!(session.shift_points(&some, ["0.1", "0"]).is_err());
        assert_eq!(session.delete_points(&some), 0);
        assert_eq!(session.leave_out(&some, true), 0);
        assert_eq!(session.project(), &before);
    }

    #[test]
    fn a_note_is_one_step_and_stays_when_its_point_goes() {
        let mut session = throw(&["Ball"]);
        session.show(3);
        session.write_note(3, " leaves the hand ").unwrap();
        assert_eq!(session.note(3), Some("leaves the hand"));
        let revision = session.revision();
        session.write_note(3, "leaves the hand").unwrap();
        assert_eq!(session.revision(), revision);
        assert!(session.write_note(3, "two\nlines").is_err());
        session.delete_points(&frames([3]));
        assert!(session.table_text().contains("leaves the hand"));
        session.undo();
        session.undo();
        assert_eq!(session.note(3), None);
        assert!(!session.table_text().contains("My note"));
        // The frame before the end has its own time, whether or not it has a point.
        session.write_note(FRAMES - 1, "ends").unwrap();
        let note = &session.project().notes[&(FRAMES - 1)];
        assert_eq!(note.time, (FRAMES - 1) as f64 / 60.0);
    }

    #[test]
    fn a_point_that_was_left_out_and_removed_counts_once_it_is_back() {
        let mut session = throw(&["Ball"]);
        session.leave_out(&frames([4]), true);
        session.show(4);
        session.remove_point();
        assert!(session.object().left_out.is_empty());
    }
}
