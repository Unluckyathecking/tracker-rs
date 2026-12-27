//! How much of a track is drawn on the video, and which labels there is room for. The window
//! and a saved video draw by the same rules.

use crate::geom::Point;
use crate::project::{ClipRange, TrackedObject};
use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

/// How to draw the track of one object.
///
/// A place that is still to be checked looks different in all of them, and is drawn in its own
/// frame whatever this says. Whoever draws has to say so if others are out of sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trail {
    pub reach: Reach,
    /// Whether a line goes from point to point.
    pub is_joined: bool,
    pub labels: Option<Labels>,
}

/// Which points are drawn while one frame is on show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Nothing,
    /// Only the one of that frame.
    Now,
    /// So many up to that frame.
    Last(usize),
    UpToNow,
    Whole,
}

/// What stands beside the points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Labels {
    pub what: Label,
    /// Beside every so many, from the first point of the track. Nought counts as one.
    pub every: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Name,
    Frame,
    Time,
}

impl Reach {
    /// From which frame to which the points are drawn while `now` is on show.
    pub fn frames<T>(
        self,
        marks: &BTreeMap<usize, T>,
        now: usize,
    ) -> Option<RangeInclusive<usize>> {
        let first = *marks.first_key_value()?.0;
        match self {
            Self::Nothing | Self::Last(0) => None,
            Self::Now => marks.contains_key(&now).then_some(now..=now),
            Self::Last(most) => {
                let mut back = marks.range(..=now).rev().map(|(frame, _)| *frame);
                let last = back.next()?;
                // Not from where there are fewer, or the end would be looked for each time.
                let from = match most {
                    1 => last,
                    _ => back.nth(most - 2).unwrap_or(first),
                };
                Some(from..=now)
            }
            Self::UpToNow => (first <= now).then_some(first..=now),
            Self::Whole => Some(first..=*marks.last_key_value()?.0),
        }
    }

    /// Whether the points stay where they are once they are drawn, however the clip goes on.
    pub fn is_lasting(self) -> bool {
        matches!(self, Self::UpToNow | Self::Whole)
    }
}

impl Trail {
    /// The points from the first of these frames to the last that get a label, with their
    /// place among all that would. The one point of [`Reach::Now`] always has one, or it
    /// would come and go.
    pub fn labelled(
        &self,
        object: &TrackedObject,
        used: Option<ClipRange>,
        frames: RangeInclusive<usize>,
    ) -> Vec<(usize, usize)> {
        let Some(labels) = self.labels else {
            return Vec::new();
        };
        if self.reach == Reach::Now {
            let own = object.marks.range(frames);
            return own.map(|(frame, _)| (*frame, 0)).collect();
        }
        let own = object.marks.keys();
        let own = own.filter(|frame| used.is_none_or(|used| used.uses(**frame)));
        let nth = own.step_by(labels.every.max(1));
        let nth = nth.enumerate();
        let nth = nth.map(|(order, frame)| (*frame, order));
        nth.skip_while(|(frame, _)| frame < frames.start())
            .take_while(|(frame, _)| frame <= frames.end())
            .collect()
    }
}

/// Whether the object was looked for between two frames and not found. Nobody knows where it
/// went, so no line may join them.
pub fn is_broken(object: &TrackedObject, used: Option<ClipRange>, from: usize, to: usize) -> bool {
    let mut missed = object.missed.range(from.min(to)..to);
    missed.any(|frame| used.is_none_or(|used| used.uses(*frame)))
}

/// The frames that lines go through, in pieces of two or more. They pass over points that
/// are left out or outside the part in use.
pub fn pieces(
    object: &TrackedObject,
    used: Option<ClipRange>,
    frames: RangeInclusive<usize>,
) -> Vec<Vec<usize>> {
    let mut pieces: Vec<Vec<usize>> = vec![Vec::new()];
    for &frame in object.marks.range(frames).map(|(frame, _)| frame) {
        if used.is_some_and(|used| !used.uses(frame)) || object.left_out.contains(&frame) {
            continue;
        }
        let last = pieces.last().and_then(|piece| piece.last());
        if last.is_some_and(|last| is_broken(object, used, *last, frame)) {
            pieces.push(Vec::new());
        }
        pieces.last_mut().expect("there is one").push(frame);
    }
    pieces.retain(|piece| piece.len() > 1);
    pieces
}

/// A label that would like to stand beside a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    pub at: Point,
    /// How wide and high it is.
    pub size: Point,
    /// Its place among those of its object. If some have to go, every other one goes first.
    pub order: usize,
}

/// Room for labels on a picture. None that is placed covers another, or a place to be
/// checked, or leaves the picture.
///
/// All of it is in the same units, whichever those are, from the top left of the picture.
#[derive(Clone, Debug)]
pub struct Room {
    size: Point,
    /// Between a point and its label.
    gap: f64,
    /// The side of the squares that things are looked up by. No label is larger.
    cell: f64,
    taken: HashMap<(i64, i64), Vec<Area>>,
    points: HashMap<(i64, i64), Vec<Point>>,
    /// The middle and the radius of each circle that is on show. There are few.
    rings: Vec<(Point, f64)>,
    /// Where something else is written. There are few, of any size.
    reserved: Vec<Area>,
}

#[derive(Clone, Copy, Debug)]
struct Area {
    min: Point,
    max: Point,
}

impl Area {
    fn meets(&self, other: &Self) -> bool {
        self.min.x < other.max.x
            && other.min.x < self.max.x
            && self.min.y < other.max.y
            && other.min.y < self.max.y
    }

    fn holds(&self, at: Point) -> bool {
        (self.min.x..=self.max.x).contains(&at.x) && (self.min.y..=self.max.y).contains(&at.y)
    }

    fn distance(&self, at: Point) -> f64 {
        let x = (self.min.x - at.x).max(at.x - self.max.x).max(0.0);
        let y = (self.min.y - at.y).max(at.y - self.max.y).max(0.0);
        x.hypot(y)
    }
}

impl Room {
    /// A picture of this size, with labels no larger than `largest`.
    pub fn new(size: Point, largest: Point, gap: f64) -> Self {
        Self {
            size,
            gap,
            cell: largest.x.max(largest.y).max(2.0 * gap).max(1.0),
            taken: HashMap::new(),
            points: HashMap::new(),
            rings: Vec::new(),
            reserved: Vec::new(),
        }
    }

    fn cell(&self, at: Point) -> (i64, i64) {
        let of = |x: f64| (x / self.cell).floor() as i64;
        (of(at.x), of(at.y))
    }

    fn is_inside(&self, at: Point) -> bool {
        (0.0..=self.size.x).contains(&at.x) && (0.0..=self.size.y).contains(&at.y)
    }

    fn take(&mut self, area: Area) {
        let cell = self.cell((area.min + area.max) * 0.5);
        self.taken.entry(cell).or_default().push(area);
    }

    /// Something else is written here, from this corner on.
    pub fn reserve(&mut self, min: Point, size: Point) {
        let max = min + size;
        self.reserved.push(Area { min, max });
    }

    /// A circle around what was followed, which labels stay out of.
    pub fn ring(&mut self, middle: Point, radius: f64) {
        self.rings.push((middle, radius));
    }

    /// A point that labels do not cover, unless there would be none at all.
    pub fn avoid(&mut self, at: Point) {
        if self.is_inside(at) {
            self.points.entry(self.cell(at)).or_default().push(at);
        }
    }

    /// A place that no label may cover, as it is to be checked.
    pub fn keep_free(&mut self, at: Point) {
        if self.is_inside(at) {
            let reach = Point::new(self.gap, self.gap);
            self.take(Area {
                min: at - reach,
                max: at + reach,
            });
        }
    }

    /// The top left corner of each label, or nothing where there is no room for it.
    pub fn place(&mut self, wishes: &[Wish]) -> Vec<Option<Point>> {
        // 0, then the odd multiples of a large power of two, and at last all the odd ones.
        // So those that stay are spread evenly.
        let rank = |order: usize| std::cmp::Reverse(order.trailing_zeros());
        let mut turns: Vec<usize> = (0..wishes.len()).collect();
        turns.sort_by_key(|&n| (rank(wishes[n].order), wishes[n].order));
        let mut corners = vec![None; wishes.len()];
        for may_cover in [false, true] {
            for &n in &turns {
                corners[n] = self.fit(&wishes[n], may_cover);
            }
            if corners.iter().any(Option::is_some) {
                break;
            }
        }
        corners
    }

    fn fit(&mut self, wish: &Wish, may_cover: bool) -> Option<Point> {
        let Wish { at, size, .. } = *wish;
        if !self.is_inside(at) {
            return None;
        }
        // Its own circle is around it.
        let own = self.rings.iter().filter(|(middle, _)| *middle == at);
        let gap = own.fold(self.gap, |gap, (_, radius)| gap.max(radius + 3.0));
        let (middle, aside) = (at - size * 0.5, gap * std::f64::consts::FRAC_1_SQRT_2);
        let (left, right) = (at.x - aside - size.x, at.x + aside);
        let (above, below) = (at.y - aside - size.y, at.y + aside);
        let corners = [
            Point::new(middle.x, at.y - gap - size.y),
            Point::new(middle.x, at.y + gap),
            Point::new(at.x + gap, middle.y),
            Point::new(at.x - gap - size.x, middle.y),
            Point::new(right, above),
            Point::new(left, above),
            Point::new(right, below),
            Point::new(left, below),
        ];
        let areas = corners.map(|min| Area {
            min,
            max: min + size,
        });
        let areas = areas.into_iter().filter(|area| self.is_free(area));
        let areas = areas.map(|area| (self.covered(&area), area));
        let areas = areas.filter(|(covered, _)| may_cover || *covered == 0);
        let (_, best) = areas.min_by_key(|(covered, _)| *covered)?;
        self.take(best);
        Some(best.min)
    }

    fn is_free(&self, area: &Area) -> bool {
        self.is_inside(area.min)
            && self.is_inside(area.max)
            && !self.around(&self.taken, area).any(|other| area.meets(other))
            && !self.reserved.iter().any(|other| area.meets(other))
            // The label of its own point is a little further away than this.
            && self.rings.iter().all(|(middle, radius)| area.distance(*middle) > radius + 1.0)
    }

    /// How many points it would cover.
    fn covered(&self, area: &Area) -> usize {
        let points = self.around(&self.points, area);
        points.filter(|at| area.holds(**at)).count()
    }

    /// What is in the squares that an area may reach, or that what reaches it is in.
    fn around<'a, T>(
        &self,
        things: &'a HashMap<(i64, i64), Vec<T>>,
        area: &Area,
    ) -> impl Iterator<Item = &'a T> {
        let (x, y) = self.cell((area.min + area.max) * 0.5);
        let cells = (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (x + i, y + j)));
        cells.filter_map(|cell| things.get(&cell)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Mark;
    use std::num::NonZeroUsize;

    fn object(frames: impl IntoIterator<Item = usize>) -> TrackedObject {
        let mut object = TrackedObject::new("Ball");
        for frame in frames {
            let at = Point::new(10.0 * frame as f64, 50.0);
            let mark = Mark::by_hand(frame as f64 / 30.0, at, 5.0);
            object.marks.insert(frame, mark);
        }
        object
    }

    #[test]
    fn each_reach_has_its_frames() {
        let marks = object([4, 5, 8, 9, 12]).marks;
        for (reach, now, expected) in [
            (Reach::Nothing, 8, None),
            (Reach::Now, 8, Some(8..=8)),
            (Reach::Now, 7, None),
            (Reach::Last(0), 8, None),
            (Reach::Last(1), 8, Some(8..=8)),
            // The last one there is, though the frame on show has none.
            (Reach::Last(1), 10, Some(9..=10)),
            (Reach::Last(3), 9, Some(5..=9)),
            (Reach::Last(3), 5, Some(4..=5)),
            (Reach::Last(usize::MAX), 9, Some(4..=9)),
            (Reach::Last(3), 3, None),
            (Reach::UpToNow, 3, None),
            (Reach::UpToNow, 9, Some(4..=9)),
            (Reach::Whole, 0, Some(4..=12)),
        ] {
            assert_eq!(reach.frames(&marks, now), expected, "{reach:?} at {now}");
        }
        let none = object([]).marks;
        for reach in [Reach::Now, Reach::Last(3), Reach::UpToNow, Reach::Whole] {
            assert_eq!(reach.frames(&none, 3), None);
        }
    }

    #[test]
    fn lines_break_only_where_it_was_looked_for() {
        let mut object = object((0..10).filter(|frame| ![3, 7].contains(frame)));
        // Frame 3 was passed over by hand, and in 7 it was not found.
        object.missed = [7].into();
        object.left_out = [5].into();
        let all = pieces(&object, None, 0..=9);
        assert_eq!(all, [vec![0, 1, 2, 4, 6], vec![8, 9]]);
        // A piece of one point has no line.
        assert_eq!(pieces(&object, None, 4..=8), [vec![4, 6]]);
        // Frame 7 is not in this part, so nothing is missing there.
        let even = ClipRange {
            start: 0,
            end: 8,
            step: NonZeroUsize::new(2).unwrap(),
        };
        assert_eq!(pieces(&object, Some(even), 0..=9), [[0, 2, 4, 6, 8]]);
    }

    #[test]
    fn labels_count_from_the_first_point() {
        let object = object((3..20).filter(|frame| *frame != 5));
        let trail = |reach, every| Trail {
            reach,
            is_joined: false,
            labels: Some(Labels {
                what: Label::Frame,
                every,
            }),
        };
        let whole = trail(Reach::Whole, 4).labelled(&object, None, 3..=19);
        assert_eq!(whole, [(3, 0), (8, 1), (12, 2), (16, 3)]);
        // The same points have one wherever it is cut off.
        let last = trail(Reach::Last(5), 4).labelled(&object, None, 10..=14);
        assert_eq!(last, [(12, 2)]);
        assert_eq!(
            trail(Reach::Now, 4).labelled(&object, None, 9..=9),
            [(9, 0)]
        );
        // An imported track may begin before the part in use, or have points between its steps.
        let part = ClipRange {
            start: 4,
            end: 18,
            step: NonZeroUsize::new(2).unwrap(),
        };
        let used = trail(Reach::Whole, 4).labelled(&object, Some(part), 3..=19);
        assert_eq!(used, [(4, 0), (12, 1)]);
        assert_eq!(
            trail(Reach::Whole, 0).labelled(&object, None, 3..=19).len(),
            16
        );
        let none = Trail {
            labels: None,
            ..trail(Reach::Whole, 1)
        };
        assert_eq!(none.labelled(&object, None, 3..=19), []);
    }

    const SIZE: Point = Point { x: 40.0, y: 14.0 };

    fn wishes(places: impl IntoIterator<Item = Point>) -> Vec<Wish> {
        let places = places.into_iter().enumerate();
        let wish = |(order, at)| Wish {
            at,
            size: SIZE,
            order,
        };
        places.map(wish).collect()
    }

    fn areas(corners: &[Option<Point>]) -> Vec<Area> {
        let areas = corners.iter().flatten().map(|min| Area {
            min: *min,
            max: *min + SIZE,
        });
        areas.collect()
    }

    #[test]
    fn labels_never_meet_or_leave_the_picture() {
        let picture = Point::new(300.0, 200.0);
        // Closer together than any label is wide, with some outside.
        let places = (0..2000).map(|n| {
            let turn = f64::from(n) * 0.05;
            Point::new(150.0, 100.0) + Point::new(turn, 0.0).rotated(turn) * 2.0
        });
        let wishes = wishes(places);
        let mut room = Room::new(picture, SIZE, 8.0);
        let doubtful = [Point::new(150.0, 60.0), Point::new(40.0, 100.0)];
        for at in doubtful {
            room.keep_free(at);
        }
        for wish in &wishes {
            room.avoid(wish.at);
        }
        let corners = room.place(&wishes);
        let areas = areas(&corners);
        assert!((20..100).contains(&areas.len()), "{}", areas.len());
        for (n, area) in areas.iter().enumerate() {
            assert!(
                areas[..n].iter().all(|other| !area.meets(other)),
                "{area:?}"
            );
            assert!(area.min.x >= 0.0 && area.max.x <= picture.x);
            assert!(area.min.y >= 0.0 && area.max.y <= picture.y);
            assert!(!doubtful.iter().any(|at| area.holds(*at)), "{area:?}");
        }
    }

    #[test]
    fn those_that_stay_are_spread_evenly() {
        let mut room = Room::new(Point::new(2000.0, 200.0), SIZE, 8.0);
        let line = (0..180).map(|n| Point::new(40.0 + 10.0 * f64::from(n), 100.0));
        let wishes = wishes(line);
        let corners = room.place(&wishes);
        let kept: Vec<usize> = (0..180).filter(|n| corners[*n].is_some()).collect();
        // Those above and those below the line.
        assert!(kept.len() >= 45, "{kept:?}");
        assert!(kept.contains(&0));
        let gaps = kept.windows(2).map(|pair| pair[1] - pair[0]);
        assert!(gaps.max().unwrap() <= 6, "{kept:?}");
    }

    #[test]
    fn a_label_stands_where_it_covers_least() {
        let at = Point::new(100.0, 100.0);
        let mut room = Room::new(Point::new(200.0, 200.0), SIZE, 8.0);
        // A track that goes straight up and down leaves the sides free.
        for n in 0..20 {
            room.avoid(Point::new(100.0, 10.0 * f64::from(n)));
        }
        let corner = room.place(&wishes([at]))[0].unwrap();
        assert_eq!(corner, Point::new(108.0, 93.0));
        // One that goes up to the right leaves the corners free, and circles are left alone.
        let mut room = Room::new(Point::new(200.0, 200.0), SIZE, 8.0);
        for n in 0..40 {
            let along = 5.0 * f64::from(n);
            room.avoid(Point::new(along, 200.0 - along));
        }
        let others = [at, Point::new(120.0, 80.0)];
        room.ring(others[1], 20.0);
        for area in areas(&room.place(&wishes(others))) {
            assert!(area.distance(others[1]) > 20.0, "{area:?}");
            assert_eq!(room.covered(&area), 0, "{area:?}");
        }
        // Nor is anything written over.
        let mut room = Room::new(Point::new(200.0, 200.0), SIZE, 8.0);
        room.reserve(Point::new(0.0, 100.0), Point::new(200.0, 100.0));
        let below = Point::new(100.0, 150.0);
        let corners = room.place(&wishes([at, below]));
        assert!(corners[0].is_some_and(|corner| corner.y + SIZE.y <= 100.0));
        assert_eq!(corners[1], None);
        // At the top left there is room below and to the right only.
        let mut room = Room::new(Point::new(200.0, 200.0), SIZE, 8.0);
        let corner = room.place(&wishes([Point::new(2.0, 9.0)]))[0].unwrap();
        assert_eq!(corner, Point::new(10.0, 2.0));
        // Nor does it matter what a damaged file has.
        let far = wishes([Point::new(f64::NAN, 9.0), Point::new(1e300, 9.0)]);
        assert_eq!(room.place(&far), [None, None]);
    }
}
