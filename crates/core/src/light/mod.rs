//! How bright parts of a picture are.
//!
//! Brightness is the value the video stores, from 0 for black to 255 for white.
//! Cameras do not store it in proportion to the light: near the middle of the
//! scale, twice the light raises it by only about a third. Compare values, but
//! do not treat them as amounts of light.

/// What brightness means and does not, in words for whoever reads the numbers.
pub const MEANING: &str = "Brightness is the number stored in the video, from 0 (black) to 255 \
    (white). It is not in proportion to the light: twice the light does not give twice the number.";

mod colour;
mod hue;
mod lamps;
mod likeness;
mod peaks;
mod profile;
mod region;
mod tops;
mod wavelength;

pub use colour::{Encoding, Light, Matrix, Range};
pub use hue::wrong_colour;
pub use lamps::{LAMP_LINES, LAMP_PAIRS, LAMP_SOURCE, LampLine, LampPair};
pub use peaks::{Channel, Peak, Peaks, peaks, peaks_unless_long};
pub use profile::{Line, LineError, Profile, ProfilePoint, profile, profile_in_pixels};
pub use region::{Reading, Region, RegionError, brightness};
pub use wavelength::{
    CAMERA_LIMIT, KnownLine, LightSpectrum, Mark, ScaleError, SpectrumPoint, Wavelength,
    WavelengthScale, light_spectrum,
};
