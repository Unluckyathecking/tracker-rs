//! What is seen along a line: the brightness, the peaks in it and how far apart they are.

use super::model::{Strip, encoding};
use crate::model::Session;
use tracker_core::calibration::Mapping;
use tracker_core::geom::{Cov2, Measured, Point, small_sample_widening};
use tracker_core::image::Yuv;
use tracker_core::light::{Channel, Encoding, Peak, Peaks, Profile, peaks, profile};
use tracker_core::measure::{Place, Ruler};

/// Points of a line in which peaks are looked for. The time that takes can grow with the
/// square of them, and this is the diagonal of a 4K picture.
const MOST_POINTS: usize = 4500;

/// How far a gap can be from a whole number of the usual gaps, as a part of one, for the
/// peaks to count as evenly spaced.
const UNEVEN: f64 = 0.2;

/// Which look along a line. Two with the same are the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Which {
    pub frame: usize,
    pub line: Strip,
    pub colour: Channel,
    /// Of the project, as the scale can change.
    pub revision: u64,
}

/// Everything that a look along a line depends on, besides the picture.
#[derive(Clone, Debug)]
pub struct Ask {
    pub which: Which,
    encoding: Encoding,
    mapping: Result<Mapping, String>,
    /// How far out every length may be together, as a fraction: one standard error.
    scale_error: f64,
    unit: String,
}

impl Ask {
    pub fn new(session: &Session, which: Which) -> Self {
        let project = session.project();
        Self {
            which,
            encoding: encoding(session),
            mapping: project.mapping().map_err(|why| why.to_string()),
            scale_error: scale_error(session, which.line).unwrap_or(0.0),
            unit: project.calibration.unit().into(),
        }
    }

    /// Read the line. This can take a while.
    pub fn look(&self, image: &Yuv) -> Result<Seen, String> {
        let mapping = self.mapping.as_ref().map_err(Clone::clone)?;
        let read = profile(image, self.encoding, &self.which.line.line(), mapping);
        let profile = read.map_err(|why| why.to_string())?;
        let found = if profile.points.len() <= MOST_POINTS {
            peaks(&profile, self.which.colour)
        } else {
            Peaks {
                peaks: Vec::new(),
                notes: vec!["The line is too long to look for peaks. Draw it shorter.".into()],
            }
        };
        let length = profile.points.last().map_or(0.0, |point| point.distance);
        // Fringes are often fractions of a millimetre apart.
        let (factor, unit) = match self.unit.as_str() {
            "m" if length < 1.0 => (1000.0, "mm"),
            unit => (1.0, unit),
        };
        Ok(Seen {
            profile,
            peaks: found.peaks,
            notes: found.notes,
            factor,
            unit: unit.into(),
            scale_error: self.scale_error,
        })
    }
}

/// As it is along the whole line, from placing the scale and from what corrects the camera.
fn scale_error(session: &Session, line: Strip) -> Option<f64> {
    let ruler = Ruler::new(session.project()).ok()?;
    let exact = |pixel| Place {
        pixel,
        cov: Cov2::default(),
    };
    let length = ruler.tape(exact(line.from), exact(line.to)).ok()?.length;
    Some(length.scale / length.value).filter(|error| error.is_finite())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub profile: Profile,
    /// With places in the unit of the profile and without the error of the scale.
    peaks: Vec<Peak>,
    /// About the peaks.
    pub notes: Vec<String>,
    /// What to multiply distances with to have them in `unit`.
    factor: f64,
    pub unit: String,
    scale_error: f64,
}

/// How far it is from one peak to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spacing {
    /// Of two peaks, so nobody can say whether there is a pattern.
    Two(Measured),
    Even {
        each: Measured,
        /// Whether there is a gap in which a peak is missing.
        has_missing: bool,
    },
    Uneven,
}

impl Seen {
    /// Distance and brightness, for a graph.
    pub fn points(&self, colour: Channel) -> Vec<[f64; 2]> {
        let point =
            |p: &tracker_core::light::ProfilePoint| [p.distance * self.factor, p.light.of(colour)];
        self.profile.points.iter().map(point).collect()
    }

    /// The same where some of the picture is as bright or as dark as it can be.
    pub fn at_limits(&self, colour: Channel) -> Vec<[f64; 2]> {
        let limits = self
            .profile
            .points
            .iter()
            .map(|p| p.clipped + p.black > 0.0);
        let points = self.points(colour).into_iter().zip(limits);
        points.filter_map(|(at, is)| is.then_some(at)).collect()
    }

    /// The places of the peaks from the start of the line.
    pub fn places(&self) -> Vec<Measured> {
        self.peaks.iter().map(|p| self.real(p.distance)).collect()
    }

    /// Of each peak after the first, from the one before it.
    pub fn gaps(&self) -> Vec<Measured> {
        let pairs = self.peaks.windows(2);
        pairs
            .map(|pair| self.real(between(pair[0].distance, pair[1].distance)))
            .collect()
    }

    pub fn spacing(&self) -> Option<Spacing> {
        let places: Vec<Measured> = self.peaks.iter().map(|peak| peak.distance).collect();
        Some(match spacing(&places)? {
            Spacing::Two(gap) => Spacing::Two(self.real(gap)),
            Spacing::Even { each, has_missing } => Spacing::Even {
                each: self.real(each),
                has_missing,
            },
            Spacing::Uneven => Spacing::Uneven,
        })
    }

    /// Where the peaks are on the picture.
    pub fn pixels(&self) -> Vec<Point> {
        let points = &self.profile.points;
        let pixel = |peak: &Peak| {
            let at = peak.distance.value;
            let after = points.partition_point(|p| p.distance < at);
            let after = after.clamp(1, points.len() - 1);
            let (a, b) = (points[after - 1], points[after]);
            let part = (at - a.distance) / (b.distance - a.distance);
            a.pixel + (b.pixel - a.pixel) * part
        };
        self.peaks.iter().map(pixel).collect()
    }

    /// In the unit to show, and with what the scale adds to how far out it may be.
    fn real(&self, length: Measured) -> Measured {
        let of_scale = self.scale_error * length.value;
        Measured::new(
            length.value * self.factor,
            length.sigma.hypot(of_scale) * self.factor,
        )
    }
}

fn between(a: Measured, b: Measured) -> Measured {
    Measured::new(b.value - a.value, a.sigma.hypot(b.sigma))
}

/// The slope of a straight line through the places against the numbers of the fringes.
/// A fringe that was not found leaves a gap in the numbers and does no harm.
fn spacing(places: &[Measured]) -> Option<Spacing> {
    if places.len() < 3 {
        return match places {
            [a, b] => Some(Spacing::Two(between(*a, *b))),
            _ => None,
        };
    }
    let gaps: Vec<f64> = places.windows(2).map(|p| p[1].value - p[0].value).collect();
    let mut sorted = gaps.clone();
    sorted.sort_by(f64::total_cmp);
    // The smaller of the two in the middle: a missing fringe only makes gaps larger.
    let usual = sorted[(sorted.len() - 1) / 2];
    let mut numbers = vec![0.0];
    for gap in &gaps {
        let steps = (gap / usual).round();
        if !(steps >= 1.0 && (gap / usual - steps).abs() <= UNEVEN) {
            return Some(Spacing::Uneven);
        }
        numbers.push(numbers.last().copied().unwrap_or(0.0) + steps);
    }
    let n = places.len() as f64;
    let mean = numbers.iter().sum::<f64>() / n;
    let middle = places.iter().map(|p| p.value).sum::<f64>() / n;
    let off: Vec<f64> = numbers.iter().map(|k| k - mean).collect();
    let spread: f64 = off.iter().map(|k| k * k).sum();
    let pairs = || off.iter().zip(places);
    let each = pairs().map(|(k, p)| k * p.value).sum::<f64>() / spread;
    // From how well each peak is placed, and from how far they are off the straight line.
    // The second also sees what the first cannot, such as a bent lens.
    let placed = pairs()
        .map(|(k, p)| (k * p.sigma).powi(2))
        .sum::<f64>()
        .sqrt()
        / spread;
    let left = pairs().map(|(k, p)| (p.value - middle - each * k).powi(2));
    let spare = places.len() - 2;
    let scattered = (left.sum::<f64>() / spare as f64 / spread).sqrt();
    let sigma = placed.max(scattered * small_sample_widening(spare));
    Some(Spacing::Even {
        each: Measured::new(each, sigma),
        has_missing: numbers.windows(2).any(|pair| pair[1] - pair[0] > 1.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::synth::Noise;

    fn at(places: &[f64], sigma: f64) -> Vec<Measured> {
        places.iter().map(|p| Measured::new(*p, sigma)).collect()
    }

    #[test]
    fn a_missing_fringe_is_counted_and_not_averaged_in() {
        let places = at(&[1.0, 3.0, 5.0, 9.0, 11.0], 0.01);
        let Some(Spacing::Even { each, has_missing }) = spacing(&places) else {
            panic!("{:?}", spacing(&places));
        };
        assert!((each.value - 2.0).abs() < 1e-9 && has_missing);
    }

    #[test]
    fn two_peaks_make_no_pattern_and_uneven_ones_no_mean() {
        assert_eq!(spacing(&at(&[4.0], 0.1)), None);
        let two = spacing(&at(&[4.0, 7.0], 0.3));
        let Some(Spacing::Two(gap)) = two else {
            panic!("{two:?}");
        };
        assert!((gap.value - 3.0).abs() < 1e-12);
        assert!((gap.sigma - 0.3 * 2f64.sqrt()).abs() < 1e-12);
        // The rings of a lamp come closer together further out.
        let rings: Vec<f64> = (1..8).map(|k| 10.0 * f64::from(k).sqrt()).collect();
        assert_eq!(spacing(&at(&rings, 0.01)), Some(Spacing::Uneven));
        assert_eq!(spacing(&at(&[1.0, 1.0, 1.0], 0.1)), Some(Spacing::Uneven));
    }

    /// Whether the errors of the peaks are stated rightly or far too small.
    #[test]
    fn at_least_95_percent_of_the_intervals_hold_the_spacing() {
        for (count, stated) in [(3, 0.05), (3, 0.005), (6, 0.05), (6, 0.005), (15, 0.05)] {
            let mut noise = Noise::new(7);
            let mut held = 0;
            for _ in 0..1000 {
                let place = |k: u32| 5.0 * f64::from(k) + 0.05 * noise.gaussian();
                let places: Vec<f64> = (0..count).map(place).collect();
                let found = spacing(&at(&places, stated));
                let Some(Spacing::Even { each, .. }) = found else {
                    panic!("{found:?}");
                };
                held += u32::from((each.value - 5.0).abs() <= 1.96 * each.sigma);
            }
            assert!(held >= 935, "{held} of 1000 with {count}, {stated}");
        }
    }
}
