//! Bright lines in a profile, placed to a fraction of a pixel.
//!
//! Bell curves on a sloping background are fitted by least squares, all those
//! that overlap together. A parabola through the top three points would lean
//! towards whole pixels.

use super::colour::Light;
use super::likeness::Likeness;
use super::profile::{Profile, ProfilePoint};
use super::tops::{Found, Top, Tops, find, groups};
use crate::geom::{Measured, small_sample_widening};
use crate::spectrum::solve::{Solved, solve};
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Which brightness to look in. Violet and deep red lamp lines are faint in the
/// overall brightness, which is mostly green.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    #[default]
    Overall,
    Red,
    Green,
    Blue,
}

impl Channel {
    pub const ALL: [Self; 4] = [Self::Overall, Self::Red, Self::Green, Self::Blue];

    /// As in a menu.
    pub fn name(self) -> &'static str {
        match self {
            Self::Overall => "All colours",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
        }
    }

    /// As on the axis of a graph.
    pub fn quantity(self) -> &'static str {
        match self {
            Self::Overall => "Brightness",
            Self::Red => "Brightness of red",
            Self::Green => "Brightness of green",
            Self::Blue => "Brightness of blue",
        }
    }
}

impl Light {
    pub fn of(self, channel: Channel) -> f64 {
        match channel {
            Channel::Overall => self.overall,
            Channel::Red => self.red,
            Channel::Green => self.green,
            Channel::Blue => self.blue,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peak {
    /// Of the centre, along the profile.
    pub distance: Measured,
    /// Above the background beside it.
    pub height: Measured,
    /// Full width at half the height, in the unit of distance.
    pub width: Measured,
    /// The top is overexposed. The place comes from the sides alone, and the
    /// height is what they suggest, not a measurement.
    pub clipped: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Peaks {
    /// In order along the profile.
    pub peaks: Vec<Peak>,
    /// Things to know before trusting the numbers.
    pub notes: Vec<String>,
}

/// Points of a line in which peaks are looked for. The time that takes can grow with the
/// square of them, and this is the diagonal of a 4K picture.
const MOST_POINTS: usize = 4500;

/// As [`peaks`], for somebody who waits for it. Of a very long line it only says that.
pub fn peaks_unless_long(profile: &Profile, channel: Channel) -> Peaks {
    if profile.points.len() <= MOST_POINTS {
        return peaks(profile, channel);
    }
    Peaks {
        peaks: Vec::new(),
        notes: vec!["The line is too long to look for peaks. Draw it shorter.".into()],
    }
}

/// Half the full width at half height, for a bell curve of unit spread.
const HALF_WIDTH: f64 = 1.177_410_022_515_474_7;

/// Find the bright lines that stand clear of the noise.
///
/// Two lines too close together to show separate tops count as one, placed between
/// them, and no note can say when. A peak wider than the others may be such a pair.
pub fn peaks(profile: &Profile, channel: Channel) -> Peaks {
    let values: Vec<f64> = profile.points.iter().map(|p| p.light.of(channel)).collect();
    let found = find(&values);
    let groups: Vec<Group> = groups(&found, &values)
        .into_iter()
        .map(|tops| Group::fit(&profile.points, &values, tops))
        .collect();
    let alike: Vec<Likeness> = groups.iter().filter_map(|g| g.likeness).collect();
    let correlation = Likeness::correlation(&alike);
    let mut peaks = Vec::new();
    let mut failed = 0;
    for group in &groups {
        for k in group.wanted.clone() {
            match group.peak(&profile.points, k, correlation) {
                Some(peak) if peak.height.value > 5.0 * peak.height.sigma => peaks.push(peak),
                _ => failed += 1,
            }
        }
    }
    let notes = notes(&peaks, failed, &found);
    Peaks { peaks, notes }
}

fn notes(peaks: &[Peak], failed: usize, found: &Found) -> Vec<String> {
    let mut notes = Vec::new();
    if peaks.iter().any(|p| p.clipped) {
        notes.push(
            "Some peaks are overexposed. They are placed by their sides alone, and their heights \
             are only estimates. Film again with less exposure."
                .into(),
        );
    }
    if failed > 0 {
        notes.push(format!(
            "Peaks seen but not measured, because their shape is not clear enough: {failed}."
        ));
    }
    if found.fringes && (found.mostly_low || failed > 0) {
        notes.push(
            "The brightness rises and falls evenly, but some peaks are too close together to be \
             measured. Film closer, so that they are at least 18 pixels apart."
                .into(),
        );
    }
    if found.at_end {
        notes.push(
            "The line may start or end part of the way up a peak, which was left out. Draw the \
             line further to include it."
                .into(),
        );
    }
    notes
}

/// Bell curves fitted together.
struct Group {
    tops: Vec<Top>,
    wanted: Range<usize>,
    /// Places of the points used, counted along the profile.
    places: Vec<usize>,
    span: (usize, usize),
    solved: Option<Solved>,
    likeness: Option<Likeness>,
}

impl Group {
    fn fit(points: &[ProfilePoint], values: &[f64], group: Tops) -> Self {
        let places: Vec<usize> = (group.from..group.to)
            .filter(|i| points[*i].clipped == 0.0)
            .collect();
        let count = group.tops.len();
        let middle = (group.from + group.to) as f64 / 2.0;
        let width = (group.to - group.from) as f64;
        let shapes = |shape: &[f64]| {
            DMatrix::from_fn(places.len(), 2 + count, |i, k| {
                let x = places[i] as f64;
                match k.checked_sub(2) {
                    None if k == 0 => 1.0,
                    None => (x - middle) / width,
                    // A place, and the log of a width, which cannot turn negative.
                    Some(k) => (-0.5 * ((x - shape[2 * k]) / shape[2 * k + 1].exp()).powi(2)).exp(),
                }
            })
        };
        let guess = |top: &Top| [top.index as f64, top.spread.ln()];
        let start = group.tops.iter().flat_map(guess).collect();
        let heard = DVector::from_iterator(places.len(), places.iter().map(|i| values[*i]));
        let enough = places.len() >= 2 + 3 * count + LEAST_SPARE;
        let solved = if enough {
            solve(&heard, shapes, start)
        } else {
            None
        };
        Self {
            tops: group.tops,
            wanted: group.wanted,
            likeness: solved.as_ref().map(|s| Likeness::of(s, &places)),
            places,
            span: (group.from, group.to),
            solved,
        }
    }

    fn spare(&self) -> usize {
        self.places.len() - (2 + 3 * self.tops.len())
    }

    fn peak(&self, points: &[ProfilePoint], k: usize, correlation: f64) -> Option<Peak> {
        let solved = self.solved.as_ref()?;
        let count = self.tops.len();
        let (height, place) = (2 + k, 2 + count + 2 * k);
        let (centre, spread) = (solved.shape[2 * k], solved.shape[2 * k + 1].exp());
        // Points that are alike tell less about the noise.
        let spare = self.spare() as f64 / (1.0 + 2.0 * correlation * correlation);
        let noise = self.likeness?.noise(correlation) * small_sample_widening(spare as usize);
        let inside = centre >= self.span.0 as f64 && centre <= (self.span.1 - 1) as f64;
        let narrow = spread < (self.span.1 - self.span.0) as f64;
        // A bell curve narrower than this is one odd point, not a line of light.
        if !inside || !narrow || spread < 0.4 {
            return None;
        }
        let before = (centre as usize).min(points.len() - 2);
        let (a, b) = (points[before].distance, points[before + 1].distance);
        let each = b - a;
        let full = 2.0 * HALF_WIDTH * spread * each;
        let clipped = points[self.span.0..self.span.1]
            .iter()
            .zip(self.span.0..)
            .any(|(p, i)| p.clipped > 0.0 && (i as f64 - centre).abs() < 3.0 * spread);
        let sigma = |place: usize, by: f64| noise * solved.sigma(&[(place, by)]);
        Some(Peak {
            distance: Measured::new(a + (centre - before as f64) * each, sigma(place, each)),
            height: Measured::new(solved.amounts[height], sigma(height, 1.0)),
            width: Measured::new(full, sigma(place + 1, full)),
            clipped,
        })
    }
}

const LEAST_SPARE: usize = 3;
