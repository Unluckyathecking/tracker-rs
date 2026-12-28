//! What the energy tool says about its numbers.

use super::model::{Change, Mass, Settings, Work};
use super::work::Verdict;
use crate::model::{Session, told, told_up};
use tracker_core::notation::{self, seconds, written};

pub const NOT_UPRIGHT: &str = "Without y as the height there is no potential energy, and no sum. \
    This is so for axes along a slope, and for a clip filmed from above.";

pub const TURNED: &str = "The axes are turned. Tick this only if you turned them to put right a \
    camera that was not held straight.";

pub const ALONG_RECTANGLE: &str = "The axes run along your rectangle. Is its height straight up \
    in reality, and not along a slope or a floor? Then tick this.";

pub const HERE_UNCHECKED: &str = "This place has not been checked. If it is wrong, so is this.";

pub const UNCHECKED: &str = "Some places have not been checked. A wrong one could change this.";

const LINKED: &str = "Speed and height come from the same points, so their errors go together. \
    How much is not known, so the ± of the sum takes the worst case. It may be too wide, but \
    this link cannot make it too small. The errors of the mass and the length move both \
    energies together, and the ± of the sum allows for that.";

pub const NOT_COVERED: &str = "± does not cover a wrong g, a wrong known length, or an object that \
    moves towards the camera or away from it. Right before and after a throw, or a bounce that \
    is not marked with the tool Bounces, speeds can be further out than ± says. The energy of spinning or stretching is not \
    counted.";

/// Kinetic energy alone needs no word on heights.
pub const NOT_COVERED_KINETIC: &str = "± does not cover a wrong known length, or an object that \
    moves towards the camera or away from it. Right before and after a throw, or a bounce that \
    is not marked with the tool Bounces, speeds can be further out than ± says. The energy of spinning is not counted.";

const DISTANCE: &str = "The length line was not as far away as the motion, so every energy here \
    is wrong. A length that is 10 % too large makes kinetic energy about 21 % too large, and \
    potential energy 10 %.";

pub fn mass(mass: &Mass) -> String {
    let Mass {
        kilograms, half, ..
    } = mass;
    let turn = notation::now().units.turn("kg");
    let (mass, half, unit) = (turn.value(*kilograms), turn.value(*half), &turn.unit);
    written(&if half > 0.0 {
        format!("{mass} ± {half} {unit}")
    } else {
        format!("{mass} {unit}, taken as exact")
    })
}

/// What the energies are worked out from and what their ± leaves out.
pub fn about(session: &Session, work: &Work<'_>) -> Vec<String> {
    let mut said = Vec::new();
    if session.project().distance_doubt().is_some() {
        said.push(DISTANCE.to_owned());
    }
    if work.is_upright {
        said.push(format!(
            "Potential energy counts from the zero of the axes, with g = {} {} taken as \
             exact and y taken as straight up. Below the zero it is negative.",
            gravity(&work.settings),
            GRAVITY
        ));
        said.extend([LINKED, NOT_COVERED].map(str::to_owned));
    } else {
        said.push(NOT_COVERED_KINETIC.to_owned());
    }
    said
}

/// For the saved table, where the window is not there to say it.
pub fn note(session: &Session, work: &Work<'_>) -> String {
    let start = format!("Energy: worked out with a mass of {}.", mass(&work.mass));
    let mut said = vec![start];
    said.extend(about(session, work));
    if !work.is_upright {
        said.push(NOT_UPRIGHT.to_owned());
    }
    said.join(" ")
}

/// The change of the sum over the clip as a number.
pub fn change(change: &Change) -> String {
    format!(
        "From {} to {} the sum changed by {}.",
        seconds(change.from, 2),
        seconds(change.to, 2),
        told(change.by, "J")
    )
}

/// What can be said of it, and no more.
pub fn verdict(verdict: Verdict) -> String {
    const BUT: &str = "That does not mean that energy was made or lost. Something besides \
        gravity may have pushed or slowed the object, or the energy went into something not \
        counted here, such as spin or heat. A wrong length, filming speed or direction of the \
        axes can do this too.";
    match verdict {
        Verdict::CannotTell { most } => format!(
            "That is within its ±, so this clip cannot tell whether the sum stayed the same. \
             It may have changed by up to {}.",
            told_up(rounded_up(most), "J")
        ),
        Verdict::Rose => format!("The sum went up by more than its ± explains. {BUT}"),
        Verdict::Fell => format!("The sum went down by more than its ± explains. {BUT}"),
    }
}

/// To two figures, and never less than it was.
fn rounded_up(number: f64) -> f64 {
    if number <= 0.0 || !number.is_finite() {
        return number;
    }
    let place = number.log10().floor() as i32 - 1;
    let figures = (number / 10f64.powi(place) - 1e-9).ceil();
    format!("{figures}e{place}").parse().unwrap_or(number)
}

/// What stands in the box for g.
pub fn gravity(settings: &Settings) -> String {
    written(&settings.gravity().to_string())
}

/// Whatever unit times have, as nobody knows g in another one.
pub const GRAVITY: &str = "m s⁻²";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_rounded_up() {
        for (number, up) in [(0.1234, 0.13), (0.12, 0.12), (99.1, 100.0), (3e-7, 3e-7)] {
            assert_eq!(rounded_up(number), up, "{number}");
        }
    }

    #[test]
    fn no_verdict_says_that_energy_was_conserved_or_lost() {
        let all = [
            Verdict::CannotTell { most: 0.2 },
            Verdict::Rose,
            Verdict::Fell,
        ];
        let [cannot, rose, fell] = all.map(verdict);
        assert!(cannot.contains("cannot tell") && cannot.contains("up to 0.2 J"));
        assert!(rose.contains("went up") && fell.contains("went down"));
        for said in [cannot, rose, fell] {
            assert!(!said.contains("conserved"), "{said}");
            assert!(!said.contains("lost") || said.contains("does not mean"));
        }
    }

    fn with_one_figure<T>(work: impl FnOnce() -> T) -> T {
        use tracker_core::notation::{Figures, Notation, Style, within};
        let style = Style {
            figures: Figures::at_most(1).unwrap(),
            ..Style::default()
        };
        let units = Default::default();
        within(Notation { units, style }, work)
    }

    #[test]
    fn a_limit_is_never_shown_smaller_than_it_is() {
        let said = with_one_figure(|| verdict(Verdict::CannotTell { most: 0.123 }));
        assert!(said.contains("up to 0.2 J"), "{said}");
    }
}
