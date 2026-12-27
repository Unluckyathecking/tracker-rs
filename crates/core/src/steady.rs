//! How a camera moved, from things in the background that stand still.
//!
//! A camera that turns, tilts, rolls or zooms on one spot changes the picture in four ways:
//! it shifts across and up, turns, and changes its size. Two fixed points in a frame give all
//! four, and more points are fitted. A shift from turning the camera also stretches the
//! picture a little towards one side, more so with a wide lens. How wide the lens is comes
//! from the points as far as they show it, and is otherwise taken to be that of a phone, with
//! a large uncertainty.
//!
//! The places of the points in the chosen frame are not taken as they are. All frames
//! together say where the points are, so an error there is smaller, and points that come into
//! view later can take over from those that leave it.
//!
//! What this cannot do:
//! - A camera that is carried along. Near things then shift more than far ones, so nothing
//!   that is moved back this way is right unless it is as far away as the fixed points. Points
//!   at different distances then disagree, and [`Steady::disagree`] says so. Points that are
//!   all as far as each other, but not as far as the motion, show nothing.
//! - A sensor that is read row by row. A quick shake bends the picture, and no shift, turn or
//!   change of size undoes that.
//! - Frames where fewer than two of the points are seen. They have no result.
//!
//! Points and frames are only numbers here; [`crate::project`] knows their names.

mod propose;

use crate::geom::{Cov2, Point, small_sample_widening_between};
use nalgebra::{DMatrix, DVector, Matrix2, Matrix4, SMatrix, SymmetricEigen, Vector2, Vector4};
use std::collections::{BTreeMap, BTreeSet};

pub use propose::{propose, radius};

/// The most points that are used. The work grows quickly with them, and more hardly help.
pub const MOST: usize = 12;

/// Fewer points than this in a frame do not give all four changes.
pub const LEAST: usize = 2;

/// With so many points, one that goes its own way can be told from the rest.
pub const TO_NAME_ONE: usize = 4;

/// The square of the longer side of the picture over the focal length, and its standard
/// error. Phones have 1.4 to 2 when they film without zoom, and 0.3 to 0.5 at twice that.
const WIDTH: (f64, f64) = (1.0, 0.6);
const WIDEST: f64 = 6.0;

/// How far tracking can understate its own errors; see [`crate::track::Fix::cov`].
const UNDERSTATED: f64 = 3.0;

/// Frames in a row that say as much as one where the errors are separate, for places followed
/// with [`crate::kinematics::FOLLOWED_LINK`] between neighbours.
const LINKED: f64 =
    (1.0 + crate::kinematics::FOLLOWED_LINK) / (1.0 - crate::kinematics::FOLLOWED_LINK);

/// Followed points can disagree by this part of the error of a click before anything is said.
/// The ± allows for it. Lenses and sensors do that much to a good clip.
const TOLERATED: f64 = 0.15;
/// How many times the tolerated square the mean square may be.
const DISAGREE: f64 = 4.0;
/// How rarely chance alone may look like that, in standard errors.
const BY_CHANCE: f64 = 3.1;
/// Places put by hand may drift from where they should be by the root of this part of the error
/// of a click before anything is said. That is still within the ±.
const DRIFT: f64 = 0.1;
/// If this part of the frames disagrees or less, those are left out. If it is more, a point
/// is at fault, or the camera.
const FEW_FRAMES: f64 = 0.2;
/// So many frames can go wrong by themselves, however few a point is seen in.
const A_FEW: usize = 3;
/// Leaving out one point has to make things this many times better, to put the blame on it.
const BETTER: f64 = 4.0;

/// Points in a frame have to be this many of their errors apart, or they do not say which way
/// the picture turned.
const APART: f64 = 10.0;

/// The nearest to the edge of view that a place can be, as a part of its depth.
const IN_VIEW: f64 = 0.1;

const ROUNDS: usize = 30;

/// Clicks on the fixed points, each with what was followed from it. The work grows quickly with
/// them, and nobody needs so many.
const MOST_CLICKS: usize = 60;

/// Where a fixed point was found in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub frame: usize,
    pub pixel: Point,
    /// As [`crate::project::Mark`] has it.
    pub cov: Cov2,
    pub run: Option<u32>,
}

/// Why the motion of the camera cannot be worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// Fewer than two fixed points in the chosen frame, or two in one place.
    NotInFrame,
    /// The points are there, but no motion fits them.
    NoFit,
    /// They were clicked again too often.
    TooMany,
}

/// The four changes from the chosen frame to another one, and the width of the lens. Lengths
/// are in longer sides of the picture, from its middle.
type Pose = Vector4<f64>;

const NO_CHANGE: Pose = Pose::new(1.0, 0.0, 0.0, 0.0);

/// Turn the camera so that the middle of the picture moves by `by`.
fn swing(at: Vector2<f64>, by: Vector2<f64>, width: f64) -> Option<Vector2<f64>> {
    let square = by.norm_squared();
    let depth = 1.0 - width * by.dot(&at);
    let slant = width / (1.0 + (1.0 + width * square).max(0.0).sqrt());
    let moved = at + by + (at * square - by * at.dot(&by)) * slant;
    (depth > IN_VIEW).then(|| moved / depth)
}

fn grow(at: Vector2<f64>, a: f64, b: f64) -> Vector2<f64> {
    Vector2::new(a * at.x - b * at.y, b * at.x + a * at.y)
}

/// From the chosen frame to another.
fn there(pose: &Pose, width: f64, at: Vector2<f64>) -> Option<Vector2<f64>> {
    Some(grow(
        swing(at, Vector2::new(pose[2], pose[3]), width)?,
        pose[0],
        pose[1],
    ))
}

/// From another frame to the chosen one.
fn back(pose: &Pose, width: f64, at: Vector2<f64>) -> Option<Vector2<f64>> {
    let square = pose[0].powi(2) + pose[1].powi(2);
    let level = grow(at, pose[0] / square, -pose[1] / square);
    swing(level, -Vector2::new(pose[2], pose[3]), width).filter(|p| p.iter().all(|x| x.is_finite()))
}

/// Between pixels and longer sides from the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    middle: Point,
    side: f64,
}

impl Frame {
    fn inward(&self, p: Point) -> Vector2<f64> {
        let p = (p - self.middle) * self.side.recip();
        Vector2::new(p.x, p.y)
    }

    fn outward(&self, p: Vector2<f64>) -> Point {
        self.middle + Point::new(p.x, p.y) * self.side
    }
}

/// One thing seen: a point as clicked once and followed from there, or as placed by hand. A
/// new click may take another spot on it.
struct Spot {
    point: usize,
    /// Whether it was followed, so that errors of neighbouring frames go together.
    is_followed: bool,
}

#[derive(Clone, Copy)]
struct Sight {
    spot: usize,
    at: Vector2<f64>,
    /// The error that it states.
    own: Matrix2<f64>,
}

/// The motion of a camera against one chosen frame.
#[derive(Clone, Debug)]
pub struct Steady {
    frame: Frame,
    chosen: usize,
    width: f64,
    poses: BTreeMap<usize, Known>,
    /// Each column is how one standard error moves what all frames share: the places of the
    /// spots and the width of the lens. They are separate from each other.
    shared: DMatrix<f64>,
    /// Points that go their own way, and so are not used.
    pub stray: Vec<usize>,
    /// Whether the points that are used still disagree by more than chance explains.
    pub disagree: bool,
    /// How many points were used.
    pub used: usize,
    /// Frames that show enough points, but whose points disagree with the other frames.
    pub odd: BTreeSet<usize>,
}

#[derive(Clone, Debug)]
struct Known {
    pose: Pose,
    /// Its own error, which it shares with no other frame.
    own: Matrix4<f64>,
    /// How what all frames share changes it.
    by_shared: DMatrix<f64>,
}

/// How a picture was moved, against the chosen frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// Where the middle of the chosen frame's picture is now, from the middle, in pixels.
    pub shift: Point,
    /// Radians, anticlockwise as seen.
    pub turn: f64,
    /// 1 if things look as large as they did.
    pub size: f64,
    /// How sure these are: across, down, turn and size, and how they go together.
    pub cov: Matrix4<f64>,
}

/// A place taken back to the chosen frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub pixel: Point,
    /// With the camera's error in that frame, but not the one that all frames share.
    pub cov: Cov2,
    /// How much larger things are there than in the frame they come from.
    pub size: f64,
}

/// Something the camera's motion may be off by, all frames together. One standard error.
#[derive(Clone, Debug, PartialEq)]
pub struct Slip {
    /// Of what all frames share.
    shared: DVector<f64>,
    /// Of the one frame that something was set in.
    alone: Option<(usize, Pose)>,
}

impl Steady {
    /// From where each point was seen, in order of frame. `size` is that of the picture and
    /// `click` the error of a click, both in pixels.
    pub fn new(
        size: (usize, usize),
        points: &[Vec<Seen>],
        chosen: usize,
        click: f64,
    ) -> Result<Self, Unknown> {
        let frame = Frame {
            middle: Point::new(size.0 as f64 / 2.0, size.1 as f64 / 2.0),
            side: size.0.max(size.1) as f64,
        };
        let mut work = Work::new(frame, points, chosen, click / frame.side);
        if work.spots.len() > MOST_CLICKS {
            return Err(Unknown::TooMany);
        }
        let mut stray = Vec::new();
        let mut found = work.settle()?;
        // One that goes its own way, then perhaps another.
        while found.is_off && work.used().len() >= TO_NAME_ONE {
            let without = |point: usize| {
                let mut work = work.clone_without(point);
                let found = work.settle().ok()?;
                Some((point, work, found))
            };
            // With nothing to spare all fits, whichever is left out. That says nothing.
            let tried = work.used().into_iter().filter_map(without);
            let judged = tried.filter(|(_, _, found)| found.free > 0.0);
            // Points come and go. Without the wrong one, frames may be lost that show the fault.
            let best = judged.min_by(|(_, _, a), (_, _, b)| {
                let lost = b.poses.len().cmp(&a.poses.len());
                let off = a.is_off.cmp(&b.is_off);
                let misfit = a.misfit.total_cmp(&b.misfit);
                off.then(if a.is_off { misfit } else { lost.then(misfit) })
            });
            let Some((point, less, better)) = best else {
                break;
            };
            if better.is_off && BETTER * better.misfit > found.misfit {
                break;
            }
            stray.push(point);
            (work, found) = (less, better);
        }
        stray.sort_unstable();
        work.finish(found, stray)
    }

    /// The frames that the camera's motion is known in.
    pub fn frames(&self) -> impl Iterator<Item = usize> {
        self.poses.keys().copied()
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    /// Take a place in a frame back to the chosen one. Nothing where the camera's motion is not
    /// known.
    pub fn place(&self, frame: usize, pixel: Point, cov: Cov2) -> Option<Placed> {
        let known = self.poses.get(&frame)?;
        let at = self.frame.inward(pixel);
        let place = |pose: &Pose, at| back(pose, self.width, at);
        let middle = place(&known.pose, at)?;
        if frame == self.chosen {
            return Some(Placed {
                pixel,
                cov,
                size: 1.0,
            });
        }
        let by_pose = slopes::<4>(|step| place(&(known.pose + step), at))?;
        let by_place = slopes::<2>(|step| place(&known.pose, at + step))?;
        let camera = by_pose * known.own * by_pose.transpose() * self.frame.side.powi(2);
        let of = |m: Matrix2<f64>| Cov2 {
            xx: m[(0, 0)],
            xy: m[(0, 1)],
            yy: m[(1, 1)],
        };
        let rows = [
            [by_place[(0, 0)], by_place[(0, 1)]],
            [by_place[(1, 0)], by_place[(1, 1)]],
        ];
        Some(Placed {
            pixel: self.frame.outward(middle),
            cov: cov.through(rows) + of(camera),
            size: by_place.determinant().abs().sqrt(),
        })
    }

    /// The same if the camera's motion was off by a part of a slip.
    pub fn place_if(&self, frame: usize, pixel: Point, slip: &Slip, by: f64) -> Option<Point> {
        let known = self.poses.get(&frame)?;
        let (pose, width) = self.slipped(frame, known, slip, by);
        Some(
            self.frame
                .outward(back(&pose, width, self.frame.inward(pixel))?),
        )
    }

    fn slipped(&self, frame: usize, known: &Known, slip: &Slip, by: f64) -> (Pose, f64) {
        let moved = &known.by_shared * &slip.shared;
        let alone = slip.alone.filter(|(at, _)| *at == frame);
        let alone = alone.map_or_else(Pose::zeros, |(_, pose)| pose);
        let pose = known.pose + (Pose::from_iterator(moved.iter().copied()) + alone) * by;
        (pose, self.width + slip.shared[slip.shared.len() - 1] * by)
    }

    /// How the picture in a frame differs from the chosen one.
    pub fn change(&self, frame: usize) -> Option<Change> {
        let known = self.poses.get(&frame)?;
        let of = |pose: &Pose, width| {
            let middle = there(pose, width, Vector2::zeros())? * self.frame.side;
            // The picture's y goes down.
            let turn = -pose[1].atan2(pose[0]);
            Some(Vector4::new(
                middle.x,
                middle.y,
                turn,
                pose[0].hypot(pose[1]),
            ))
        };
        let found = of(&known.pose, self.width)?;
        let own = root(&known.own);
        let shared = (0..self.shared.ncols()).map(|k| self.way(k));
        let alone = (0..4).map(|k| self.alone(frame, own.column(k).into_owned()));
        let mut cov = Matrix4::zeros();
        for slip in shared.chain(alone) {
            let at = |by| {
                let (pose, width) = self.slipped(frame, known, &slip, by);
                of(&pose, width)
            };
            let by = (at(STEP)? - at(-STEP)?) * (0.5 / STEP);
            cov += by * by.transpose();
        }
        Some(Change {
            shift: Point::new(found[0], found[1]),
            turn: found[2],
            size: found[3],
            cov,
        })
    }

    /// Where a place in the chosen frame is seen in another.
    pub fn seen(&self, frame: usize, pixel: Point) -> Option<Point> {
        let known = self.poses.get(&frame)?;
        let at = there(&known.pose, self.width, self.frame.inward(pixel))?;
        Some(self.frame.outward(at))
    }

    fn way(&self, k: usize) -> Slip {
        Slip {
            shared: self.shared.column(k).into_owned(),
            alone: None,
        }
    }

    fn alone(&self, frame: usize, by: Pose) -> Slip {
        Slip {
            shared: DVector::zeros(self.shared.nrows()),
            alone: Some((frame, by)),
        }
    }

    /// The separate ways in which what all frames share can be off, as far as they move any of
    /// these places by more than `least` pixels. `set_in` is a frame in which something was set
    /// that everything counts from, so that the error of that one frame matters to all.
    pub fn slips(&self, places: &[(usize, Point)], set_in: Option<usize>, least: f64) -> Vec<Slip> {
        let ways = self.shared.ncols();
        // How far each moves each place.
        let mut moved = DMatrix::zeros(2 * places.len(), ways);
        for k in 0..ways {
            let slip = self.way(k);
            for (i, (frame, pixel)) in places.iter().enumerate() {
                let at = |by| self.place_if(*frame, *pixel, &slip, by);
                if let (Some(a), Some(b)) = (at(STEP), at(-STEP)) {
                    let by = (a - b) * (0.5 / STEP);
                    (moved[(2 * i, k)], moved[(2 * i + 1, k)]) = (by.x, by.y);
                }
            }
        }
        // The same errors, sorted by how much they matter to these places.
        let sorted = SymmetricEigen::new(moved.transpose() * &moved);
        let mut slips: Vec<Slip> = (0..ways)
            .map(|k| sorted.eigenvectors.column(k))
            .filter(|way| (&moved * way).iter().any(|by| by.abs() > least))
            .map(|way| Slip {
                shared: &self.shared * way,
                alone: None,
            })
            .collect();
        let set_in = set_in.filter(|frame| *frame != self.chosen);
        if let Some((frame, known)) = set_in.and_then(|f| Some((f, self.poses.get(&f)?))) {
            let own = root(&known.own);
            slips.extend((0..4).map(|k| self.alone(frame, own.column(k).into_owned())));
        }
        slips
    }
}

/// Part of a standard error that is small enough for everything to change evenly.
const STEP: f64 = 0.1;

/// Slopes of a place by some numbers near nothing.
fn slopes<const N: usize>(
    place: impl Fn(SMatrix<f64, N, 1>) -> Option<Vector2<f64>>,
) -> Option<SMatrix<f64, 2, N>> {
    const H: f64 = 1e-5;
    let mut found = SMatrix::<f64, 2, N>::zeros();
    for k in 0..N {
        let mut step = SMatrix::<f64, N, 1>::zeros();
        step[k] = H;
        let slope = (place(step)? - place(-step)?) / (2.0 * H);
        (found[(0, k)], found[(1, k)]) = (slope.x, slope.y);
    }
    Some(found)
}

/// Columns that are separate errors, together with this covariance.
fn root(cov: &Matrix4<f64>) -> Matrix4<f64> {
    let parts = SymmetricEigen::new(*cov);
    parts.eigenvectors * Matrix4::from_diagonal(&parts.eigenvalues.map(|v| v.max(0.0).sqrt()))
}

#[derive(Clone)]
struct Work {
    frame: Frame,
    chosen: usize,
    click: f64,
    spots: std::rc::Rc<Vec<Spot>>,
    /// What is used, by frame.
    sights: BTreeMap<usize, Vec<Sight>>,
    odd: BTreeSet<usize>,
}

/// A solution.
#[derive(Clone)]
struct Found {
    spots: Vec<Option<Vector2<f64>>>,
    width: f64,
    poses: BTreeMap<usize, Pose>,
    /// Mean square of what is left, over what is tolerated.
    misfit: f64,
    /// The numbers to spare. With none, everything fits.
    free: f64,
    is_off: bool,
}

/// One round of least squares, as far as the covariance needs it.
struct Normal {
    /// Of what is shared, once the frames are taken out.
    shared: DMatrix<f64>,
    right: DVector<f64>,
    frames: BTreeMap<usize, Part>,
}

struct Part {
    /// Inverse of what the frame's points say about its pose.
    inverse: Matrix4<f64>,
    right: Pose,
    /// How it goes with what is shared, for these columns. It has nothing to do with the rest.
    columns: Vec<usize>,
    across: DMatrix<f64>,
    own: Matrix4<f64>,
}

impl Work {
    fn new(frame: Frame, points: &[Vec<Seen>], chosen: usize, click: f64) -> Self {
        let mut spots = Vec::new();
        let mut sights: BTreeMap<usize, Vec<Sight>> = BTreeMap::new();
        for (point, seen) in points.iter().take(MOST).enumerate() {
            let mut runs: BTreeMap<Option<u32>, Vec<&Seen>> = BTreeMap::new();
            for seen in seen {
                runs.entry(seen.run).or_default().push(seen);
            }
            // One place alone is as good as its click.
            let (alone, runs): (Vec<_>, Vec<_>) = runs
                .into_iter()
                .partition(|(run, seen)| run.is_none() || seen.len() == 1);
            let alone: Vec<&Seen> = alone.into_iter().flat_map(|(_, seen)| seen).collect();
            let runs = runs.into_iter().map(|(_, seen)| (true, seen));
            let runs = std::iter::once((false, alone)).chain(runs);
            for (is_followed, seen) in runs.filter(|(_, seen)| !seen.is_empty()) {
                let spot = spots.len();
                spots.push(Spot { point, is_followed });
                let mut last = None;
                // Backwards, as the place that was clicked is no better than the next.
                for seen in seen.iter().rev() {
                    let own = match is_followed {
                        true => {
                            let stated = Some(seen.cov).filter(|cov| cov.sigma_max() > 0.0);
                            let cov = stated.or(last).unwrap_or(Cov2::round(click * frame.side));
                            last = Some(cov);
                            sound(cov, frame.side)
                        }
                        false => Matrix2::identity() * click.powi(2),
                    };
                    let at = frame.inward(seen.pixel);
                    let sight = Sight { spot, at, own };
                    sights.entry(seen.frame).or_default().push(sight);
                }
            }
        }
        Self {
            frame,
            chosen,
            click,
            spots: std::rc::Rc::new(spots),
            sights,
            odd: BTreeSet::new(),
        }
    }

    fn clone_without(&self, point: usize) -> Self {
        let mut less = self.clone();
        // Without it, a frame may no longer be odd. But it was left out for a reason.
        for sights in less.sights.values_mut() {
            sights.retain(|sight| self.spots[sight.spot].point != point);
        }
        less
    }

    /// The points that are used.
    fn used(&self) -> BTreeSet<usize> {
        let sights = self.sights.values().flatten();
        sights.map(|sight| self.spots[sight.spot].point).collect()
    }

    /// Solve, and leave out the few frames that disagree with the rest.
    fn settle(&mut self) -> Result<Found, Unknown> {
        let mut found = self.solve(None)?;
        for _ in 0..4 {
            let odd: Vec<usize> = found
                .poses
                .keys()
                .copied()
                .filter(|frame| *frame != self.chosen && self.is_odd(&found, *frame))
                .collect();
            let judged = found
                .poses
                .keys()
                .filter(|frame| self.sights[*frame].len() > LEAST);
            if odd.is_empty() || odd.len() as f64 > FEW_FRAMES * judged.count() as f64 {
                break;
            }
            if self.is_a_points_fault(&odd) {
                found.is_off = true;
                break;
            }
            for frame in odd {
                self.leave_out(&found, frame);
            }
            found = self.solve(Some(found))?;
        }
        Ok(found)
    }

    /// Whether these frames, few as they are of all, are many of those that some point is seen
    /// in. Left out one by one, they would hide that it moves.
    fn is_a_points_fault(&self, odd: &[usize]) -> bool {
        let before = self.odd.len();
        let is_seen = |frame: &usize, point: usize| {
            let mut sights = self.sights[frame].iter();
            sights.any(|sight| self.spots[sight.spot].point == point)
        };
        self.used().into_iter().any(|point| {
            let all = self.sights.keys().filter(|f| is_seen(f, point)).count();
            let bad = odd.iter().filter(|f| is_seen(f, point)).count();
            // Those before were most likely its own too.
            bad > 0 && bad + before >= A_FEW && (bad + before) as f64 > FEW_FRAMES * all as f64
        })
    }

    /// Only the point that is off, if the others can show which that is.
    fn leave_out(&mut self, found: &Found, frame: usize) {
        let sights = self.sights[&frame].clone();
        if sights.len() >= TO_NAME_ONE {
            let without = |k: usize| {
                let mut rest = sights.clone();
                rest.remove(k);
                let pose = self.pose(&rest, &found.spots, found.width, found.poses[&frame])?;
                let (left, free) = self.left(&rest, found, &pose);
                (left <= limit(free)).then_some((left, rest))
            };
            let rest = (0..sights.len()).filter_map(without);
            if let Some((_, rest)) = rest.min_by(|a, b| a.0.total_cmp(&b.0)) {
                self.sights.insert(frame, rest);
                return;
            }
        }
        self.sights.remove(&frame);
        self.odd.insert(frame);
    }

    fn is_odd(&self, found: &Found, frame: usize) -> bool {
        let (left, free) = self.left(&self.sights[&frame], found, &found.poses[&frame]);
        free > 0.0 && left > limit(free)
    }

    /// Sum of squares over what is tolerated, and the numbers to spare.
    fn left(&self, sights: &[Sight], found: &Found, pose: &Pose) -> (f64, f64) {
        let known = sights.iter().filter_map(|sight| {
            let off = sight.at - there(pose, found.width, found.spots[sight.spot]?)?;
            Some(off.dot(&(self.tolerated(sight).try_inverse()? * off)))
        });
        let known: Vec<f64> = known.collect();
        (known.iter().sum(), (2 * known.len()) as f64 - 4.0)
    }

    fn tolerated(&self, sight: &Sight) -> Matrix2<f64> {
        match self.spots[sight.spot].is_followed {
            true => {
                sight.own * UNDERSTATED.powi(2)
                    + Matrix2::identity() * (TOLERATED * self.click).powi(2)
            }
            false => sight.own,
        }
    }

    /// The error that a place has among all frames. Neighbours are off together, so they say
    /// less than their number.
    fn weight(&self, sight: &Sight, frame: usize) -> Matrix2<f64> {
        let linked = match self.spots[sight.spot].is_followed && frame != self.chosen {
            true => LINKED,
            false => 1.0,
        };
        (sight.own * linked).try_inverse().unwrap_or_default()
    }

    fn is_apart(&self, sights: &[Sight], spots: &[Option<Vector2<f64>>]) -> bool {
        let known: Vec<&Sight> = sights.iter().filter(|s| spots[s.spot].is_some()).collect();
        let error = |s: &Sight| s.own.trace().sqrt();
        let apart = |a: &Sight, b: &Sight| {
            self.spots[a.spot].point != self.spots[b.spot].point
                && (a.at - b.at).norm() > APART * error(a).max(error(b))
        };
        known.iter().any(|a| known.iter().any(|b| apart(a, b)))
    }

    /// The pose that fits a frame best, for spots that are known.
    fn pose(
        &self,
        sights: &[Sight],
        spots: &[Option<Vector2<f64>>],
        width: f64,
        start: Pose,
    ) -> Option<Pose> {
        let mut pose = start;
        for _ in 0..ROUNDS {
            let (mut normal, mut right) = (Matrix4::zeros(), Pose::zeros());
            for sight in sights {
                let Some(spot) = spots[sight.spot] else {
                    continue;
                };
                let weight = sight.own.try_inverse()?;
                let slope = slopes::<4>(|step| there(&(pose + step), width, spot))?;
                normal += slope.transpose() * weight * slope;
                right += slope.transpose() * weight * (sight.at - there(&pose, width, spot)?);
            }
            let step = normal.try_inverse()? * right;
            pose += step;
            if !pose.iter().all(|x| x.is_finite()) {
                return None;
            }
            if step.norm() < 1e-10 {
                break;
            }
        }
        Some(pose)
    }

    /// Shift, turn and size alone, from the two spots that are furthest apart.
    fn guess(&self, sights: &[Sight], spots: &[Option<Vector2<f64>>]) -> Option<Pose> {
        let known: Vec<_> = sights
            .iter()
            .filter_map(|s| Some((spots[s.spot]?, s.at)))
            .collect();
        let pairs = known.iter().flat_map(|a| known.iter().map(move |b| (a, b)));
        let apart = |(a, b): &(&(Vector2<f64>, _), &(Vector2<f64>, _))| (a.0 - b.0).norm();
        let (a, b) = pairs.max_by(|a, b| apart(a).total_cmp(&apart(b)))?;
        let (from, to) = (b.0 - a.0, b.1 - a.1);
        let square = from.norm_squared();
        let (x, y) = (
            from.dot(&to) / square,
            (from.x * to.y - from.y * to.x) / square,
        );
        let grown = x * x + y * y;
        let by = grow(a.1, x / grown, -y / grown) - a.0;
        let pose = Pose::new(x, y, by.x, by.y);
        pose.iter().all(|x| x.is_finite()).then_some(pose)
    }

    /// Where everything is, roughly, going out from the chosen frame.
    fn start(&self) -> Result<Found, Unknown> {
        let mut spots = vec![None; self.spots.len()];
        let chosen = self.sights.get(&self.chosen).ok_or(Unknown::NotInFrame)?;
        for sight in chosen {
            spots[sight.spot] = Some(sight.at);
        }
        if !self.is_apart(chosen, &spots) {
            return Err(Unknown::NotInFrame);
        }
        let mut poses = BTreeMap::from([(self.chosen, NO_CHANGE)]);
        let used: BTreeSet<usize> = self.sights.values().flatten().map(|s| s.spot).collect();
        loop {
            let mut new = false;
            let mut seen: BTreeMap<usize, Vec<Vector2<f64>>> = BTreeMap::new();
            for (frame, sights) in &self.sights {
                if !poses.contains_key(frame) && self.is_apart(sights, &spots) {
                    let pose = self.guess(sights, &spots);
                    let pose = pose.and_then(|p| self.pose(sights, &spots, WIDTH.0, p));
                    if let Some(pose) = pose {
                        poses.insert(*frame, pose);
                        new = true;
                    }
                }
                let Some(pose) = poses.get(frame) else {
                    continue;
                };
                for sight in sights.iter().filter(|s| spots[s.spot].is_none()) {
                    let at = back(pose, WIDTH.0, sight.at);
                    seen.entry(sight.spot).or_default().extend(at);
                }
            }
            for (spot, seen) in seen {
                let mean = seen.iter().sum::<Vector2<f64>>() / seen.len().max(1) as f64;
                spots[spot] = (!seen.is_empty()).then_some(mean);
                new |= spots[spot].is_some();
            }
            // A new click on a point that was known already.
            for k in 0..spots.len() {
                let is_same = |j: &usize| self.spots[*j].point == self.spots[k].point;
                if spots[k].is_none() && used.contains(&k) {
                    let other = (0..spots.len()).filter(is_same).find_map(|j| spots[j]);
                    spots[k] = other;
                    new |= other.is_some();
                }
            }
            if !new {
                break;
            }
        }
        Ok(Found {
            spots,
            width: WIDTH.0,
            poses,
            misfit: 0.0,
            free: 0.0,
            is_off: false,
        })
    }

    /// The spots that are seen in frames with a pose.
    fn seen_in(&self, poses: &BTreeMap<usize, Pose>) -> BTreeSet<usize> {
        let sights = poses.keys().filter_map(|frame| self.sights.get(frame));
        sights.flatten().map(|sight| sight.spot).collect()
    }

    fn solve(&self, start: Option<Found>) -> Result<Found, Unknown> {
        let mut found = match start {
            Some(mut found) => {
                found
                    .poses
                    .retain(|frame, _| self.sights.contains_key(frame));
                found
            }
            None => self.start()?,
        };
        // Without a frame that they are seen in, nothing says where these are.
        let seen = self.seen_in(&found.poses);
        for (k, spot) in found.spots.iter_mut().enumerate() {
            *spot = spot.filter(|_| seen.contains(&k));
        }
        for _ in 0..ROUNDS {
            let normal = self.normal(&found).ok_or(Unknown::NoFit)?;
            let inverse = normal.shared.clone().try_inverse().ok_or(Unknown::NoFit)?;
            let step = inverse * &normal.right;
            for (k, spot) in found.spots.iter_mut().enumerate() {
                if let Some(spot) = spot {
                    *spot += Vector2::new(step[2 * k], step[2 * k + 1]);
                }
            }
            let last = step.len() - 1;
            found.width = (found.width + step[last]).clamp(0.0, WIDEST);
            let mut most = step.amax();
            for (frame, part) in &normal.frames {
                let across = &part.across * step.select_rows(&part.columns);
                let right = part.right - Pose::from_iterator(across.iter().copied());
                let by = part.inverse * right;
                most = most.max(by.amax());
                *found.poses.get_mut(frame).ok_or(Unknown::NoFit)? += by;
            }
            if !most.is_finite() {
                return Err(Unknown::NoFit);
            }
            if most < 1e-9 {
                break;
            }
        }
        let (mut left, mut free) = (0.0, 0.0);
        for (frame, pose) in &found.poses {
            let sights = &self.sights[frame];
            let (part, spare) = self.left(sights, &found, pose);
            left += part;
            free += spare;
        }
        // The chosen frame has no pose to fit, but its points and all others have places.
        free += 4.0 - 2.0 * found.spots.iter().flatten().count() as f64;
        found.misfit = left / free.max(1.0);
        found.free = free;
        found.is_off = free > 0.0 && left > limit(free) || self.drifts(&found);
        Ok(found)
    }

    /// Whether what is left of places put by hand goes the same way from frame to frame. Clicks
    /// are off by chance, each in its own way, so then something else is at work.
    fn drifts(&self, found: &Found) -> bool {
        let mut last: BTreeMap<usize, Vector2<f64>> = BTreeMap::new();
        let (mut alike, mut spread, mut count) = (0.0, 0.0, 0.0);
        for (frame, pose) in &found.poses {
            for sight in &self.sights[frame] {
                let spot = found.spots[sight.spot];
                let Some(expected) = spot.and_then(|spot| there(pose, found.width, spot)) else {
                    continue;
                };
                if self.spots[sight.spot].is_followed {
                    continue;
                }
                let off = (sight.at - expected) / self.click;
                if let Some(last) = last.insert(sight.spot, off) {
                    alike += last.dot(&off);
                    spread += last.norm_squared() * off.norm_squared() / 2.0;
                    count += 2.0;
                }
            }
        }
        alike > BY_CHANCE * spread.sqrt() && alike > DRIFT * count
    }

    fn normal(&self, found: &Found) -> Option<Normal> {
        let count = 2 * self.spots.len() + 1;
        let last = count - 1;
        let mut shared = DMatrix::zeros(count, count);
        let mut right = DVector::zeros(count);
        let mut frames = BTreeMap::new();
        for (frame, pose) in &found.poses {
            let is_chosen = *frame == self.chosen;
            let (mut own, mut to_pose) = (Matrix4::zeros(), Pose::zeros());
            let mut middle = Matrix4::zeros();
            let sights = &self.sights[frame];
            let spots: BTreeSet<usize> = sights.iter().map(|sight| sight.spot).collect();
            let columns = spots.into_iter().flat_map(|spot| [2 * spot, 2 * spot + 1]);
            let columns: Vec<usize> = columns.chain([last]).collect();
            let mut across = DMatrix::zeros(4, columns.len());
            for sight in sights {
                let Some(spot) = found.spots[sight.spot] else {
                    continue;
                };
                let weight = self.weight(sight, *frame);
                let off = sight.at - there(pose, found.width, spot)?;
                let by_spot = slopes::<2>(|step| there(pose, found.width, spot + step))?;
                let by_width = slopes::<1>(|step| there(pose, found.width + step[0], spot))?;
                let at = 2 * sight.spot;
                let mut add = |i: usize, j: usize, value: f64| shared[(i, j)] += value;
                let square = by_spot.transpose() * weight * by_spot;
                let mixed = by_spot.transpose() * weight * by_width;
                for i in 0..2 {
                    for j in 0..2 {
                        add(at + i, at + j, square[(i, j)]);
                    }
                    add(at + i, last, mixed[i]);
                    add(last, at + i, mixed[i]);
                }
                add(last, last, (by_width.transpose() * weight * by_width)[0]);
                let to_spot = by_spot.transpose() * weight * off;
                right[at] += to_spot[0];
                right[at + 1] += to_spot[1];
                right[last] += (by_width.transpose() * weight * off)[0];
                if is_chosen {
                    continue;
                }
                let by_pose = slopes::<4>(|step| there(&(pose + step), found.width, spot))?;
                let weighed = by_pose.transpose() * weight;
                own += weighed * by_pose;
                middle += weighed * sight.own * weighed.transpose();
                to_pose += weighed * off;
                let part = weighed * by_spot;
                let of_width = weighed * by_width;
                let column = columns.partition_point(|column| *column < at);
                for i in 0..4 {
                    across[(i, column)] += part[(i, 0)];
                    across[(i, column + 1)] += part[(i, 1)];
                    across[(i, columns.len() - 1)] += of_width[i];
                }
            }
            if is_chosen {
                continue;
            }
            let inverse = own.try_inverse()?;
            let taken = across.transpose() * inverse;
            let square: DMatrix<f64> = &taken * &across;
            let mixed: DVector<f64> = &taken * to_pose;
            for (i, row) in columns.iter().enumerate() {
                right[*row] -= mixed[i];
                for (j, column) in columns.iter().enumerate() {
                    shared[(*row, *column)] -= square[(i, j)];
                }
            }
            let part = Part {
                columns,
                inverse,
                right: to_pose,
                across,
                own: inverse * middle * inverse,
            };
            frames.insert(*frame, part);
        }
        shared[(last, last)] += WIDTH.1.powi(-2);
        right[last] += (WIDTH.0 - found.width) * WIDTH.1.powi(-2);
        self.tie(found, &mut shared, &mut right);
        Some(Normal {
            shared,
            right,
            frames,
        })
    }

    /// Clicks on the same point are only as far apart as clicks are.
    fn tie(&self, found: &Found, shared: &mut DMatrix<f64>, right: &mut DVector<f64>) {
        let used = self.seen_in(&found.poses);
        for (k, spot) in self.spots.iter().enumerate() {
            let is_same = |j: &usize| self.spots[*j].point == spot.point && used.contains(j);
            let before = (0..k).rev().find(is_same);
            let both = before.and_then(|j| Some((j, found.spots[j]?, found.spots[k]?)));
            let Some((j, a, b)) = both.filter(|_| used.contains(&k)) else {
                // Nothing may be left without any say, or there is no solution.
                if !used.contains(&k) || found.spots[k].is_none() {
                    shared[(2 * k, 2 * k)] += 1.0;
                    shared[(2 * k + 1, 2 * k + 1)] += 1.0;
                }
                continue;
            };
            let clicks = [j, k]
                .iter()
                .filter(|k| self.spots[**k].is_followed)
                .count();
            let weight = 1.0 / (clicks.max(1) as f64 * self.click.powi(2));
            for i in 0..2 {
                let (at, other) = (2 * j + i, 2 * k + i);
                shared[(at, at)] += weight;
                shared[(other, other)] += weight;
                shared[(at, other)] -= weight;
                shared[(other, at)] -= weight;
                right[at] += weight * (b[i] - a[i]);
                right[other] -= weight * (b[i] - a[i]);
            }
        }
    }

    /// How much larger the errors are than stated, for one frame and for all frames together.
    fn level(&self, found: &Found) -> [f64; 2] {
        let (mut left, mut free, mut worth) = (0.0, 0.0, 0.0);
        let mut followed = false;
        for (frame, pose) in &found.poses {
            let mut seen = 0.0;
            let mut linked = 1.0;
            for sight in &self.sights[frame] {
                let spot = found.spots[sight.spot];
                let expected = spot.and_then(|spot| there(pose, found.width, spot));
                let (Some(expected), Some(weight)) = (expected, sight.own.try_inverse()) else {
                    continue;
                };
                let off = sight.at - expected;
                left += off.dot(&(weight * off));
                seen += 2.0;
                if self.spots[sight.spot].is_followed {
                    linked = LINKED;
                    followed = true;
                }
            }
            free += seen - 4.0;
            worth += (seen - 4.0) / linked;
        }
        let places = 2.0 * found.spots.iter().flatten().count() as f64 - 4.0;
        (free, worth) = (free - places, worth - places);
        let doubt = if followed { UNDERSTATED } else { 1.0 };
        if worth < 1.0 {
            return [1.0, doubt];
        }
        let level = (left / free).sqrt().max(1.0);
        [
            level,
            (level * small_sample_widening_between(worth)).min(level.max(doubt)),
        ]
    }

    fn finish(self, found: Found, stray: Vec<usize>) -> Result<Steady, Unknown> {
        let [alone, together] = self.level(&found);
        let normal = self.normal(&found).ok_or(Unknown::NoFit)?;
        let inverse = normal.shared.try_inverse().ok_or(Unknown::NoFit)?;
        if !(together * inverse.sum()).is_finite() {
            return Err(Unknown::NoFit);
        }
        let parts = SymmetricEigen::new((&inverse + inverse.transpose()) * 0.5);
        let sizes = parts.eigenvalues.map(|v| v.max(0.0).sqrt() * together);
        let shared = &parts.eigenvectors * DMatrix::from_diagonal(&sizes);
        let count = shared.nrows();
        let known = |(frame, pose): (&usize, &Pose)| {
            let part = normal.frames.get(frame);
            let mut by_shared = DMatrix::zeros(4, count);
            if let Some(part) = part {
                let by = part.inverse * &part.across;
                for (k, column) in part.columns.iter().enumerate() {
                    by_shared.set_column(*column, &-by.column(k));
                }
            }
            let known = Known {
                pose: *pose,
                own: part.map_or_else(Matrix4::zeros, |part| part.own * alone.powi(2)),
                by_shared,
            };
            (*frame, known)
        };
        Ok(Steady {
            frame: self.frame,
            chosen: self.chosen,
            width: found.width,
            poses: found.poses.iter().map(known).collect(),
            shared,
            stray,
            disagree: found.is_off,
            used: self.used().len(),
            odd: self.odd,
        })
    }
}

/// The largest sum of squares that is no reason for doubt (Wilson and Hilferty 1931).
fn limit(free: f64) -> f64 {
    let ninth = 2.0 / (9.0 * free.max(1.0));
    let by_chance = free * (1.0 - ninth + BY_CHANCE * ninth.sqrt()).powi(3);
    by_chance.max(DISAGREE * free)
}

/// An error that has an inverse, from whatever is stated.
fn sound(cov: Cov2, side: f64) -> Matrix2<f64> {
    /// In pixels. Nothing is found more exactly.
    const LEAST: f64 = 0.005;
    let least = LEAST * LEAST;
    let both = 0.99 * (cov.xx.max(0.0) * cov.yy.max(0.0)).sqrt();
    let xy = cov.xy.clamp(-both, both);
    Matrix2::new(cov.xx.max(0.0) + least, xy, xy, cov.yy.max(0.0) + least) / side.powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    const SIZE: (usize, usize) = (1920, 1080);

    fn seen(frame: usize, x: f64, y: f64) -> Seen {
        Seen {
            frame,
            pixel: Point::new(x, y),
            cov: Cov2::round(0.05),
            run: Some(0),
        }
    }

    #[test]
    fn going_there_and_back_leads_to_the_same_place() {
        let mut noise = Noise::new(4301);
        for _ in 0..200 {
            let mut some = |size: f64| size * noise.gaussian();
            let pose = Pose::new(1.0 + some(0.1), some(0.1), some(0.2), some(0.2));
            let (width, at) = (1.0 + some(0.1), Vector2::new(some(0.2), some(0.2)));
            let again = back(&pose, width, there(&pose, width, at).unwrap()).unwrap();
            assert!((again - at).norm() < 1e-12, "{pose:?} {at:?} {again:?}");
        }
    }

    /// Two points are enough for a shift, a turn and a change of size together.
    #[test]
    fn two_points_give_all_there_is() {
        let from = [Point::new(400.0, 300.0), Point::new(1500.0, 700.0)];
        let middle = Point::new(960.0, 540.0);
        let turned = |p: Point| {
            let (sin, cos) = 0.02f64.sin_cos();
            let p = p - middle;
            middle + Point::new(cos * p.x + sin * p.y, cos * p.y - sin * p.x) * 1.05
        };
        let points = from.map(|p| {
            let to = turned(p);
            vec![seen(0, p.x, p.y), seen(1, to.x, to.y)]
        });
        let steady = Steady::new(SIZE, &points, 0, 2.4).unwrap();
        let change = steady.change(1).unwrap();
        assert!(change.shift.length() < 1e-3, "{change:?}");
        assert!((change.turn - 0.02).abs() < 1e-6, "{change:?}");
        assert!((change.size - 1.05).abs() < 1e-6, "{change:?}");
        for p in from {
            let again = steady.place(1, turned(p), Cov2::default()).unwrap();
            assert!(again.pixel.distance(p) < 1e-3, "{again:?}");
            assert!((again.size - 1.0 / 1.05).abs() < 1e-5, "{again:?}");
            assert!(steady.seen(1, p).unwrap().distance(turned(p)) < 1e-3);
        }
        // The chosen frame is what it is.
        let same = steady.place(0, from[0], Cov2::round(1.0)).unwrap();
        assert_eq!((same.pixel, same.cov), (from[0], Cov2::round(1.0)));
    }

    /// A project file can hold anything that is not impossible.
    #[test]
    fn no_places_however_odd_do_any_harm() {
        let mut noise = Noise::new(4302);
        let (mut solved, mut refused) = (0, 0);
        for _ in 0..300 {
            let mut pick = |n: usize| (noise.uniform() * n as f64) as usize % n;
            let count = pick(6);
            let points: Vec<Vec<Seen>> = (0..count)
                .map(|_| {
                    let frames: BTreeSet<usize> = (0..pick(9)).map(|_| pick(8)).collect();
                    let mut place = || [-19_200.0, 0.0, 5.0, 960.0, 1920.0, 21_120.0][pick(6)];
                    let mut one = |frame| Seen {
                        pixel: Point::new(place(), place()),
                        cov: Cov2::round([0.0, 1e-200, 0.05, 2000.0][frame % 4]),
                        run: [None, Some(0), Some(1)][frame % 3],
                        ..seen(frame, 0.0, 0.0)
                    };
                    frames.into_iter().map(&mut one).collect()
                })
                .collect();
            let Ok(steady) = Steady::new(SIZE, &points, 0, 2.4) else {
                refused += 1;
                continue;
            };
            solved += 1;
            for frame in 0..9 {
                let at = Point::new(300.0, 200.0);
                if let Some(placed) = steady.place(frame, at, Cov2::round(0.1)) {
                    let sum = placed.pixel.x + placed.pixel.y + placed.cov.xx + placed.cov.yy;
                    assert!(sum.is_finite(), "{placed:?}");
                }
                steady.change(frame);
            }
            steady.slips(
                &[(0, Point::default()), (3, Point::default())],
                Some(2),
                0.1,
            );
        }
        assert!(solved > 0 && refused > 0, "{solved} {refused}");
    }

    #[test]
    fn far_too_many_clicks_are_refused() {
        let click = |run: u32| {
            [0, 1].map(|k| Seen {
                run: Some(run),
                ..seen(k + 2 * run as usize, 100.0, 100.0)
            })
        };
        let point: Vec<Seen> = (0..100).flat_map(click).collect();
        let refused = Steady::new(SIZE, &[point.clone(), point], 0, 2.4);
        assert_eq!(refused.unwrap_err(), Unknown::TooMany);
    }
}
