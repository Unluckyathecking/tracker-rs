//! What is read along the line: brightness, the peaks in it, and their wavelengths once
//! enough lines are known.

use super::model::{Spectrum, Spot, Strip};
use crate::model::told;
use tracker_core::geom::{Measured, Point};
use tracker_core::image::Yuv;
use tracker_core::light::{
    Encoding, KnownLine, Light, LightSpectrum, Peak, Profile, ScaleError, Wavelength,
    WavelengthScale, light_spectrum, peaks_unless_long, profile_in_pixels, wrong_colour,
};
use tracker_core::table::{Decimal, Value};

/// Which look at a spectrum. Two with the same are the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Which {
    pub frame: usize,
    pub part: Spectrum,
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub profile: Profile,
    pub peaks: Vec<Peak>,
    /// About the peaks.
    notes: Vec<String>,
    /// None while fewer than two lines are known.
    pub scale: Option<Result<Scaled, String>>,
}

#[derive(Clone, Debug)]
pub struct Scaled {
    scale: WavelengthScale,
    pub spectrum: LightSpectrum,
    /// How far each known line is off the scale, in nanometres.
    pub off: Vec<f64>,
}

/// What the scale says of a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    /// It is one of the known lines, by its number.
    Known(usize),
    At(Wavelength),
    /// Too far out for the scale to reach, or there is no scale.
    None,
}

/// Read the spectrum. This can take a while.
pub fn look(image: &Yuv, encoding: Encoding, which: &Which) -> Result<Seen, String> {
    let line = which.part.line.ok_or("There is no line.")?;
    let read = profile_in_pixels(image, encoding, &line.line());
    let profile = read.map_err(|why| why.to_string())?;
    let found = peaks_unless_long(&profile, which.part.colour);
    let scale = (which.part.known.len() >= 2).then(|| scaled(&which.part, &line, &profile));
    Ok(Seen {
        profile,
        peaks: found.peaks,
        notes: found.notes,
        scale,
    })
}

fn scaled(part: &Spectrum, line: &Strip, profile: &Profile) -> Result<Scaled, String> {
    let known = part.known.iter().map(|known| {
        Some(KnownLine {
            place: known.spot.place(line)?,
            wavelength: known.nanometres(),
        })
    });
    let known: Option<Vec<KnownLine>> = known.collect();
    let known = known.ok_or(
        "The line has been turned too far from how it ran when the known lines were marked. Turn \
         it back, or mark them again.",
    )?;
    let scale = WavelengthScale::through(&known, part.may_bend).map_err(|why| in_words(&why))?;
    let off = known.iter().map(|known| {
        let there = scale.at(Measured::new(known.place.value, 0.0));
        there.map_or(f64::NAN, |there| known.wavelength.value - there.value.value)
    });
    Ok(Scaled {
        off: off.collect(),
        spectrum: light_spectrum(profile, &scale),
        scale,
    })
}

fn in_words(why: &ScaleError) -> String {
    match why {
        ScaleError::Repeated | ScaleError::TooClose => {
            "Two known lines are at the same place, or have the same wavelength. Delete one of \
             them."
        }
        ScaleError::Disordered => {
            "The known lines are in the wrong order. Along the line their wavelengths have to \
             rise all the way, or fall all the way. Delete the one that is wrong and mark it again."
        }
        ScaleError::TooFewMarks => "Mark at least two known lines.",
        ScaleError::BadMark => "One of the known lines cannot be used. Delete it.",
    }
    .into()
}

impl Scaled {
    pub fn at(&self, place: Measured) -> Option<Wavelength> {
        self.scale.at(place)
    }

    /// Typical distance of the known lines from the scale. None with two.
    pub fn miss(&self) -> Option<f64> {
        self.scale.miss
    }

    pub fn bend(&self) -> Option<Measured> {
        self.scale.bend()
    }
}

/// A wavelength as text. Beyond the known lines, or with only two, nothing checks the scale,
/// so there is no ±.
pub fn say(wavelength: &Wavelength) -> String {
    if wavelength.is_judged {
        return told(wavelength.value, "nm");
    }
    let value = Value::measured(wavelength.value).map(Value::not_known);
    value.map_or("not known".into(), |value| {
        format!("about {}", value.with_unit(Decimal::Point, "nm"))
    })
}

impl Seen {
    pub fn scaled(&self) -> Option<&Scaled> {
        self.scale.as_ref()?.as_ref().ok()
    }

    pub fn reading(&self, which: &Which, peak: &Peak) -> Reading {
        if let Some(known) = self.known(which, peak) {
            return Reading::Known(known);
        }
        let there = self.scaled().and_then(|scaled| scaled.at(peak.distance));
        there.map_or(Reading::None, Reading::At)
    }

    /// Which known line was marked at this peak, in this picture.
    fn known(&self, which: &Which, peak: &Peak) -> Option<usize> {
        let line = which.part.line?;
        let far = |spot: &Spot| {
            let place = spot
                .place(&line)
                .filter(|_| spot.is_here(&line, which.frame))?;
            Some((place.value - peak.distance.value).abs())
        };
        let all = which.part.known.iter().enumerate();
        let near = all.filter_map(|(k, known)| Some((k, far(&known.spot)?)));
        let near = near.min_by(|a, b| a.1.total_cmp(&b.1))?;
        (near.1 <= 0.5 * peak.width.value).then_some(near.0)
    }

    /// The peak at a place along the line, if the place is on it, or within `near` pixels and
    /// no further off than the peak is wide. In a large photo that is shown small, a hand
    /// reaches over many pixels, and another place may be meant.
    pub fn peak_at(&self, place: f64, near: f64) -> Option<&Peak> {
        let far = |peak: &Peak| (peak.distance.value - place).abs();
        let peak = self.peaks.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
        let wide = peak.width.value;
        (far(peak) <= near.clamp(0.5 * wide, wide)).then_some(peak)
    }

    pub fn spot(&self, which: &Which, peak: &Peak) -> Option<Spot> {
        Some(Spot {
            at: self.profile.pixel_at(peak.distance.value)?,
            angle: which.part.line?.angle(),
            error: peak.distance.sigma,
            frame: which.frame,
            width: which.part.line?.width,
            is_clipped: peak.clipped,
        })
    }

    /// How wide the peak at a place is, in nanometres. None without a scale or a peak there.
    pub fn nanometres_wide(&self, place: f64) -> Option<f64> {
        let peak = self.peak_at(place, 0.0)?;
        let (at, half) = (peak.distance.value, 0.5 * peak.width.value);
        let scaled = self.scaled()?;
        let there = |at: f64| Some(scaled.at(Measured::new(at, 0.0))?.value.value);
        Some((there(at + half)? - there(at - half)?).abs())
    }

    /// Where the peaks are on the picture.
    pub fn pixels(&self) -> impl Iterator<Item = Point> {
        let places = self.peaks.iter().map(|peak| peak.distance.value);
        places.filter_map(|at| self.profile.pixel_at(at))
    }

    /// What is wrong, or may be, with the most important first.
    pub fn warnings(&self, which: &Which) -> Vec<String> {
        let mut said = Vec::new();
        let Some(line) = which.part.line else {
            return said;
        };
        let known = &which.part.known;
        for known in known.iter().filter(|k| k.spot.is_here(&line, which.frame)) {
            let light = known.spot.place(&line).and_then(|at| self.above_dark(at));
            if let Some(colour) = light.and_then(|l| wrong_colour(l, known.wavelength)) {
                said.push(format!(
                    "The line marked as {} looks {colour}, and light of that wavelength is not. \
                     Check that the known lines are not swapped.",
                    known.name()
                ));
            }
        }
        let clipped: Vec<String> = known
            .iter()
            .filter(|known| known.spot.is_clipped)
            .map(|known| known.name())
            .collect();
        if !clipped.is_empty() {
            said.push(format!(
                "Overexposed where it was marked: {}. Its place is unsure, so every ± may be too \
                 small. Film again with less exposure.",
                clipped.join(", ")
            ));
        }
        if known.iter().any(|known| known.spot.frame != which.frame) {
            said.push(
                "Known lines were marked in another picture of the clip. They hold here only if \
                 neither the camera nor the grating has moved."
                    .into(),
            );
        }
        let moved = known.iter().filter(|k| !k.spot.is_as_marked(&line));
        let moved: Vec<String> = moved.map(|known| known.name()).collect();
        if !moved.is_empty() {
            said.push(format!(
                "The line has been moved, turned or made wider or narrower since these were \
                 marked: {}. If the lines of light are slanted or bent, their places are wrong \
                 now, and the ± does not cover it. Delete these marks and set them again.",
                moved.join(", ")
            ));
        }
        // Its first says what brightness is.
        said.extend(self.profile.notes.iter().skip(1).cloned());
        said.extend(self.notes.iter().cloned());
        if let Some(scaled) = self.scaled() {
            said.extend(scaled.scale.notes.iter().cloned());
            if which.part.may_bend && known.len() >= WavelengthScale::LEAST_TO_BEND {
                said.extend(about_bend(scaled.bend()));
            }
        }
        said
    }

    /// The light at a place, less the darkest along the line.
    fn above_dark(&self, at: Measured) -> Option<Light> {
        let there = self.profile.light_at(at.value)?;
        let least = |of: fn(&Light) -> f64| {
            let all = self.profile.points.iter().map(|point| of(&point.light));
            of(&there) - all.fold(f64::INFINITY, f64::min)
        };
        Some(Light {
            red: least(|l| l.red),
            green: least(|l| l.green),
            blue: least(|l| l.blue),
            overall: least(|l| l.overall),
        })
    }
}

fn about_bend(bend: Option<Measured>) -> Option<String> {
    match bend {
        None => Some(
            "No slight bend fits these known lines, so the scale is straight. Check them.".into(),
        ),
        Some(bend) if bend.value <= 1.96 * bend.sigma => Some(
            "The bend is no larger than its ±, so these lines do not show that there is one. \
             A straight scale will do."
                .into(),
        ),
        Some(_) => None,
    }
}
