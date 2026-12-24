//! Wavelengths of well-known lamps, for setting a scale.

/// A bright line of a common lamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampLine {
    pub element: &'static str,
    /// Nanometres, in air.
    pub wavelength: f64,
}

/// Where [`LAMP_LINES`] comes from.
pub const LAMP_SOURCE: &str = "J. E. Sansonetti and W. C. Martin, Handbook of Basic Atomic \
    Spectroscopic Data, NIST, https://www.nist.gov/pml/handbook-basic-atomic-spectroscopic-data";

const fn line(element: &'static str, wavelength: f64) -> LampLine {
    LampLine {
        element,
        wavelength,
    }
}

/// Strong visible lines, rounded to 0.01 nm. Lines within 0.1 nm of each other are
/// given once, as a mean weighted by the strengths in the same tables.
pub const LAMP_LINES: [LampLine; 28] = [
    line("Hydrogen", 410.17),
    line("Hydrogen", 434.05),
    line("Hydrogen", 486.13),
    line("Hydrogen", 656.28),
    line("Helium", 447.15),
    line("Helium", 471.32),
    line("Helium", 492.19),
    line("Helium", 501.57),
    line("Helium", 587.57),
    line("Helium", 667.82),
    line("Helium", 706.52),
    line("Neon", 540.06),
    line("Neon", 585.25),
    line("Neon", 614.31),
    line("Neon", 640.22),
    line("Neon", 650.65),
    line("Neon", 703.24),
    line("Sodium", 589.00),
    line("Sodium", 589.59),
    line("Cadmium", 467.81),
    line("Cadmium", 479.99),
    line("Cadmium", 508.58),
    line("Cadmium", 643.85),
    line("Mercury", 404.66),
    line("Mercury", 435.83),
    line("Mercury", 546.07),
    line("Mercury", 576.96),
    line("Mercury", 579.07),
];
