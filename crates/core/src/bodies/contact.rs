//! Find where two objects meet, and which frames to measure either side.

use super::lines::{LEAST, MIN_FRAMES, fit_lines};
use super::{Body, BodyError, Span, shared_frames};
use crate::geom::Point;
use crate::kinematics::Sample;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// A suggestion, to be shown and adjusted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    /// Where the lines through the motion before and after cross.
    pub time: f64,
    pub before: Span,
    pub after: Span,
    /// What to know before using it.
    pub notes: Vec<String>,
}

/// Suggest the frames before and after a collision between two objects.
///
/// Looks for the clearest sudden change in how one moves past the other, while
/// they are closing in. An object that bounces off a wall is moving away from the
/// other one, or closes in faster afterwards. Frames during the contact are left
/// out, and each span runs for as long as the objects keep a steady velocity, or
/// slow down or speed up evenly.
pub fn find_contact(bodies: &[Body; 2]) -> Result<Contact, BodyError> {
    for body in bodies {
        body.check()?;
    }
    let rows = shared_frames(&[&bodies[0].track, &bodies[1].track]);
    let kink = clearest_kink(&rows).ok_or(BodyError::NoContact)?;
    let noise = usual_noise(&rows, kink.time);
    let (mut end, mut start) = (kink.split, kink.split);
    // A frame taken during the contact shows neither motion.
    let blurred = |k: usize| (rows[k].time() - kink.time).abs() <= kink.doubt;
    while end > 0 && (blurred(end - 1) || rows[end - 1].time() > kink.time) {
        end -= 1;
    }
    while start < rows.len() && (blurred(start) || rows[start].time() < kink.time) {
        start += 1;
    }
    let push = change_of_velocity(&rows[..end], &rows[start..]);
    let mut early: Vec<Vec<Sample>> = rows[..end].iter().rev().cloned().collect();
    let mut late = rows[start..].to_vec();
    let (mut hidden, mut seen, mut shortened) = (start - end, 0, false);
    for side in [&mut early, &mut late] {
        let skip = unsettled(side, &push, &noise);
        side.drain(..skip);
        if side.len() < MIN_FRAMES {
            return Err(BodyError::NoContact);
        }
        let (count, bent) = steady_count(side, kink.time);
        side.truncate(count);
        shortened |= bent;
        hidden += skip;
        seen += count;
    }
    // A turn that takes longer than the steady motion around it may as well be
    // part of a swing.
    if hidden > seen {
        return Err(BodyError::NoContact);
    }
    let span = |a: &[Sample], b: &[Sample]| Span {
        from: a[0].time,
        to: b[0].time,
    };
    let bending = "Further from the contact the objects do not move steadily, nor slow down or speed up evenly. Only the nearer frames are suggested.";
    Ok(Contact {
        time: kink.time,
        before: span(&early[early.len() - 1], &early[0]),
        after: span(&late[0], &late[late.len() - 1]),
        notes: shortened.then(|| bending.to_owned()).into_iter().collect(),
    })
}

trait Row {
    fn time(&self) -> f64;
}

impl Row for Vec<Sample> {
    fn time(&self) -> f64 {
        self[0].time
    }
}

/// A sudden change of relative velocity.
struct Kink {
    /// First frame after it.
    split: usize,
    time: f64,
    /// How far out that time could be, with half a frame for the exposure.
    doubt: f64,
    clarity: f64,
}

fn clearest_kink(rows: &[Vec<Sample>]) -> Option<Kink> {
    /// Judged so that steady motion with noise almost never passes.
    const CLEAR: f64 = 50.0;
    const REACHES: [usize; 6] = [6, 9, 14, 21, 42, 84];
    let times: Vec<f64> = rows.iter().map(Row::time).collect();
    let gaps: Vec<Point> = rows.iter().map(|r| r[0].position - r[1].position).collect();
    let stated: Vec<f64> = rows
        .iter()
        .map(|r| (r[0].cov + r[1].cov).sigma_max())
        .collect();
    let last = rows.len().checked_sub(MIN_FRAMES)?;
    let mut best: Option<Kink> = None;
    for split in MIN_FRAMES..=last {
        for (k, &reach) in REACHES.iter().enumerate() {
            let around = split.saturating_sub(reach)..(split + reach).min(rows.len());
            // A longer reach adds nothing once every frame is in.
            if k > 0 && REACHES[k - 1] >= split.max(rows.len() - split) {
                break;
            }
            let found = kink_at(&times, &gaps, &stated, around, split);
            let least = best.as_ref().map_or(CLEAR, |b| b.clarity);
            best = found.filter(|f| f.clarity > least).or(best);
        }
    }
    best
}

/// Compare a line either side of `split` with one smooth curve through it all.
fn kink_at(
    times: &[f64],
    gaps: &[Point],
    stated: &[f64],
    around: Range<usize>,
    split: usize,
) -> Option<Kink> {
    let origin = times[split];
    let trends = |frames: Range<usize>| {
        let axis = |pick: fn(&Point) -> f64| {
            let values: Vec<f64> = gaps[frames.clone()].iter().map(pick).collect();
            trend(&times[frames.clone()], &values, origin)
        };
        [axis(|p| p.x), axis(|p| p.y)]
    };
    let [bx, by] = trends(around.start..split);
    let [ax, ay] = trends(split..around.end);
    let gap = Point::new(bx.value, by.value);
    let (into, out) = (
        Point::new(bx.slope, by.slope),
        Point::new(ax.slope, ay.slope),
    );
    let dot = |a: Point, b: Point| a.x * b.x + a.y * b.y;
    if dot(into, gap) >= 0.0 || dot(out, gap) <= dot(into, gap) {
        return None;
    }
    let count = around.len();
    let shortest = (split - around.start).min(around.end - split);
    let usual = median(stated[around.clone()].to_vec());
    let floor = (LEAST * usual).max(1e-12).powi(2);
    let kinked = bx.off_line + by.off_line + ax.off_line + ay.off_line;
    let smooth: f64 = trends(around).iter().map(|t| t.off_curve).sum();
    let noise = (kinked / (2 * count - 8) as f64).max(floor);
    // The two lines cross where the change of velocity has made up the
    // difference between them.
    let change = out - into;
    let jump = Point::new(ax.value, ay.value) - gap;
    let time = origin - dot(jump, change) / dot(change, change);
    // The end of a line is known to about 2 sigma over the root of its count.
    let miss = 2.0 * (2.0 * noise / shortest as f64).sqrt() / change.length();
    Some(Kink {
        split,
        time,
        doubt: 3.0 * miss + (times[split] - times[split - 1]) / 2.0,
        clarity: (smooth - kinked) / noise,
    })
}

/// A line through values against time, and how badly it and a parabola miss.
struct Trend {
    /// At the origin.
    value: f64,
    slope: f64,
    off_line: f64,
    off_curve: f64,
}

fn trend(times: &[f64], values: &[f64], origin: f64) -> Trend {
    let n = times.len() as f64;
    let middle = times.iter().sum::<f64>() / n;
    let mean = values.iter().sum::<f64>() / n;
    let mut sums = [0.0; 4];
    for (t, v) in times.iter().zip(values) {
        let (t, v) = (t - middle, v - mean);
        for (sum, term) in sums.iter_mut().zip([t * t, t.powi(3), t * v, v * v]) {
            *sum += term;
        }
    }
    let [tt, ttt, tv, vv] = sums;
    let slope = tv / tt;
    // The part of t squared that no line explains, and how much of it is in v.
    let (mut size, mut found) = (0.0, 0.0);
    for (t, v) in times.iter().zip(values) {
        let t = t - middle;
        let curve = t * t - tt / n - t * ttt / tt;
        size += curve * curve;
        found += curve * (v - mean - slope * t);
    }
    let off_line = (vv - slope * tv).max(0.0);
    Trend {
        value: mean + slope * (origin - middle),
        slope,
        off_line,
        off_curve: (off_line - found * found / size).max(0.0),
    }
}

/// One coordinate of one object: its values and their stated uncertainties.
fn coordinate(rows: &[Vec<Sample>], k: usize) -> (Vec<f64>, Vec<f64>) {
    let pick = |r: &Vec<Sample>| {
        let s = r[k / 2];
        if k.is_multiple_of(2) {
            (s.position.x, s.cov.sigma_x())
        } else {
            (s.position.y, s.cov.sigma_y())
        }
    };
    rows.iter().map(pick).unzip()
}

/// Typical noise of each coordinate, from the scatter about short curves. Only
/// the half furthest from the contact count, because a long contact bends many.
fn usual_noise(rows: &[Vec<Sample>], contact: f64) -> [f64; 4] {
    const SHORT: usize = 8;
    /// Median over mean of a chi-squared variable with 5 degrees of freedom.
    const MEDIAN: f64 = 0.870;
    let mut windows: Vec<&[Vec<Sample>]> = rows.windows(SHORT).collect();
    let distance = |w: &[Vec<Sample>]| (w[0].time() + w[SHORT - 1].time() - 2.0 * contact).abs();
    windows.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
    windows.truncate(windows.len().div_ceil(2));
    [0, 1, 2, 3].map(|k| {
        let scatter = windows.iter().map(|w| {
            let times: Vec<f64> = w.iter().map(Row::time).collect();
            trend(&times, &coordinate(w, k).0, times[0]).off_curve / (SHORT - 3) as f64
        });
        let noise = (median(scatter.collect()) / MEDIAN).sqrt();
        noise.max(LEAST * median(coordinate(rows, k).1)).max(1e-12)
    })
}

/// Few enough frames that gentle bending, from friction, does not count.
const NEARBY: usize = 10;

/// How much faster each coordinate changes after the contact than before it.
fn change_of_velocity(before: &[Vec<Sample>], after: &[Vec<Sample>]) -> [f64; 4] {
    let near = [
        &before[before.len().saturating_sub(NEARBY)..],
        &after[..after.len().min(NEARBY)],
    ];
    [0, 1, 2, 3].map(|k| {
        let [into, out] = near.map(|side| {
            let times: Vec<f64> = side.iter().map(Row::time).collect();
            trend(&times, &coordinate(side, k).0, 0.0).slope
        });
        out - into
    })
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// How many frames, counting from the contact, are off the motion beyond them. A
/// contact between springs or magnets can last several.
///
/// While it lasts, both objects are pushed the way their velocities change, so
/// their positions stray from the steady motion either side in that direction.
/// One test along it is keener than one for each coordinate.
fn unsettled(rows: &[Vec<Sample>], push: &[f64; 4], noise: &[f64; 4]) -> usize {
    /// Noise alone passes this about once in 160 times.
    const CLEAR: f64 = 2.5;
    let size = |k: usize| (push[k] / noise[k]).powi(2);
    let size = (0..4).map(size).sum::<f64>().sqrt();
    let mut skip = 0;
    while rows.len() > skip + MIN_FRAMES + 1 {
        let beyond = &rows[skip + 1..rows.len().min(skip + 1 + NEARBY)];
        let times: Vec<f64> = beyond.iter().map(Row::time).collect();
        let strayed = |k: usize| {
            let line = trend(&times, &coordinate(beyond, k).0, rows[skip].time());
            let value = coordinate(&rows[skip..=skip], k).0[0];
            (value - line.value) * push[k] / noise[k].powi(2)
        };
        // The error of a line just past its end, with that of the point.
        let error = (1.0 + 4.0 / beyond.len() as f64).sqrt();
        if (0..4).map(strayed).sum::<f64>() <= CLEAR * error * size {
            break;
        }
        skip += 1;
    }
    // The next frame may have been moved too, by too little to show.
    if skip > 0 { skip + 1 } else { 0 }
}

/// How many frames, counting from the contact at the time `at`, to measure from,
/// and whether uneven motion made that fewer than there are.
///
/// Uneven motion shows only once it has moved the velocity at the contact by up to
/// ten times its uncertainty. That ratio grows as the length to the power 3.5, so
/// half of the length at which it shows brings it down to about one. Even slowing,
/// from friction, does not count, because it is allowed for.
fn steady_count(rows: &[Vec<Sample>], at: f64) -> (usize, bool) {
    // Noise in fewer frames than this looks uneven too often.
    const START: usize = 10;
    let mut count = START.min(rows.len());
    while !fit_lines(&rows[..count], Some(at)).bent.contains(&true) {
        if count == rows.len() {
            return (count, false);
        }
        count = (count + count.div_ceil(4)).min(rows.len());
    }
    ((count / 2).max(MIN_FRAMES), true)
}
