//! How bright parts of a picture are.
//!
//! Brightness is the value the video stores, from 0 for black to 255 for white.
//! Cameras do not store it in proportion to the light: near the middle of the
//! scale, twice the light raises it by only about a third. Compare values, but
//! do not treat them as amounts of light.

mod colour;
mod lamps;
mod likeness;
mod peaks;
mod profile;
mod region;
mod tops;
mod wavelength;

pub use colour::{Encoding, HdrError, Light, Matrix, Range};
pub use lamps::{LAMP_LINES, LAMP_SOURCE, LampLine};
pub use peaks::{Channel, Peak, Peaks, peaks};
pub use profile::{Line, LineError, Profile, ProfilePoint, profile};
pub use region::{Reading, Region, RegionError, brightness};
pub use wavelength::{
    CAMERA_LIMIT, LightSpectrum, Mark, ScaleError, SpectrumPoint, Wavelength, WavelengthScale,
    light_spectrum,
};
