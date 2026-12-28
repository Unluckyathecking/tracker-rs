//! A curve through numbers that somebody measured by hand or brought from elsewhere: any
//! quantity against any other, with a ± along both axes, along one, or with none at all.
//!
//! The fitting is that of [`crate::fit`] and [`fit_points`]. Those take what is along the
//! bottom as exact, so an uncertainty there is turned into one of the height: on a slope of
//! 2, a point that is 1 to the side is 2 too high. The slope is known only once there is a
//! curve, so it is fitted a few times over. A straight line has [`straight`] for that, which
//! needs no such rounds.
//!
//! What is assumed: the points have nothing to do with each other, and nor do the two errors
//! of a point. What moves all of them at once, such as a ruler that is too long, no fit can
//! see.

use super::points::{Points, fit_points};
use super::{Curve, CustomError};
use crate::expr::Powers;
use crate::fit::{
    Common, Datum, Doubt, Fit, FitError, Model, Neighbours, Pair, StraightDoubt, StraightError,
    Together, believable, fit_runs_from, straight,
};
use crate::geom::Measured;
use thiserror::Error;

/// How often to go back with the slope of the last curve. It settles after two or three.
const ROUNDS: usize = 4;

/// The curve to find. Its `t` is what is along the bottom, counted from 0.
#[derive(Clone, Copy, Debug)]
pub enum Sought<'a> {
    Ready(Model),
    /// With a number for each parameter that is held, and for each that says where to start.
    Typed {
        curve: &'a Curve,
        held: &'a [Option<f64>],
        starts: &'a [Option<f64>],
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PairsFit {
    /// In the order that the curve has them, with those that were held.
    pub parameters: Vec<Measured>,
    /// Powers of the unit up the side and of that along the bottom in the unit of each. None
    /// where nobody can tell.
    pub powers: Vec<Option<Powers>>,
    /// How far a point typically lies above or below the curve.
    pub rms: f64,
    /// What to know before trusting it, the most serious first.
    pub doubts: Vec<PairsDoubt>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq)]
pub enum PairsDoubt {
    #[error(
        "The points lie much further from the curve than their ± allows. It may be the wrong curve, so the ± of its numbers is not known."
    )]
    Misses,
    /// Nothing is left over that could tell how uncertain they are.
    #[error(
        "The points lie exactly on the curve and have no ± of their own, so nothing tells how uncertain its numbers are."
    )]
    Exact,
    #[error(
        "The points lie about {0:.0} times as far from the curve as their ± says. Your ± may be too small, or it may be the wrong curve."
    )]
    Wide(f64),
    #[error(
        "Neighbouring points lie off the curve together, so it may be the wrong curve. The ± may be too small if so."
    )]
    Linked,
    #[error(
        "The points are not spread out far along the bottom axis for how uncertain they are there. The ± of the numbers is rough."
    )]
    Blurred,
}

#[derive(Clone, Debug, Error, PartialEq)]
pub enum PairsError {
    #[error(transparent)]
    Straight(#[from] StraightError),
    #[error(transparent)]
    Ready(#[from] FitError),
    #[error(transparent)]
    Typed(#[from] CustomError),
}

impl PairsFit {
    /// Whether the ± of the numbers can be shown.
    pub fn is_known(&self) -> bool {
        let none = [PairsDoubt::Misses, PairsDoubt::Exact];
        !self.doubts.iter().any(|doubt| none.contains(doubt))
    }

    /// The parameters alone, as [`Sought::at`] takes them.
    pub fn values(&self) -> Vec<f64> {
        self.parameters.iter().map(|m| m.value).collect()
    }
}

impl Sought<'_> {
    pub fn at(&self, parameters: &[f64], x: f64) -> f64 {
        match self {
            Self::Ready(model) => model.at(parameters, x),
            Self::Typed { curve, .. } => curve.at(parameters, x),
        }
    }

    fn powers(&self) -> Vec<Option<Powers>> {
        match self {
            Self::Ready(model) => {
                let all = model.parameters().iter();
                all.map(|(_, up, along)| Some([f64::from(*up), f64::from(*along)]))
                    .collect()
            }
            Self::Typed { curve, held, .. } => {
                let powers = curve.powers([1.0, 0.0], held);
                powers.unwrap_or_else(|| vec![None; curve.parameters.len()])
            }
        }
    }
}

/// Fit a curve to points in any order. Their times are not used: neighbours are those side by
/// side along the bottom. An uncertainty of zero means that none was given.
///
/// The uncertainties of the numbers come from how far the points lie from the curve, as all
/// others in this program do. If the points have some of their own, those say how much each
/// one counts, and the result is never surer than they make it.
///
/// This can take seconds for a typed curve. It ends soon after `is_wanted` says no.
pub fn fit_pairs(
    sought: Sought<'_>,
    pairs: &[Pair],
    is_wanted: &dyn Fn() -> bool,
) -> Result<PairsFit, PairsError> {
    let mut pairs = pairs.to_vec();
    for pair in &mut pairs {
        pair.time = pair.x.value;
    }
    pairs.sort_by(|a, b| a.time.total_cmp(&b.time));
    // One that lacks its ± along an axis gets the usual one there, whatever it has along the
    // other: it must not count for more than those that have both.
    let [xs, ys] = [|p: &Pair| p.x.sigma, |p: &Pair| p.y.sigma]
        .map(|of: fn(&Pair) -> f64| believable(pairs.iter().map(of).collect()));
    for ((pair, x), y) in pairs.iter_mut().zip(xs).zip(ys) {
        (pair.x.sigma, pair.y.sigma) = (x, y);
    }
    let is_stated = pairs.iter().any(|p| p.x.sigma > 0.0 || p.y.sigma > 0.0);
    let (parameters, mut doubts) = match sought {
        Sought::Ready(Model::Line) => line(&pairs)?,
        Sought::Ready(model) => {
            let once = |data: &[Datum], _: Option<&[f64]>| ready(model, data, is_stated);
            rounds(sought, &pairs, once)?
        }
        Sought::Typed {
            curve,
            held,
            starts,
        } => {
            let once = |data: &[Datum], last: Option<&[f64]>| {
                let from = last.map(|values| values.iter().copied().map(Some).collect::<Vec<_>>());
                let starts = from.as_deref().unwrap_or(starts);
                typed(curve, data, held, starts, is_stated, is_wanted)
            };
            rounds(sought, &pairs, once)?
        }
    };
    let values: Vec<f64> = parameters.iter().map(|m| m.value).collect();
    let miss = |p: &Pair| p.y.value - sought.at(&values, p.x.value);
    let square: f64 = pairs.iter().map(|p| miss(p).powi(2)).sum();
    let rms = (square / pairs.len() as f64).sqrt();
    if is_stated {
        let free = held_none(sought, parameters.len());
        let sigmas = sigmas(&pairs, |x| sought.at(&values, x));
        let square: f64 = pairs
            .iter()
            .zip(sigmas)
            .map(|(p, s)| (miss(p) / s).powi(2))
            .sum();
        let wide = (square / pairs.len().saturating_sub(free).max(1) as f64).sqrt();
        // Twice would hardly ever come about by chance, even with few points.
        if wide >= 2.5 && !doubts.contains(&PairsDoubt::Misses) {
            doubts.insert(0, PairsDoubt::Wide(wide));
        }
    } else {
        doubts.retain(|doubt| *doubt != PairsDoubt::Misses);
        let size = pairs.iter().map(|p| p.y.value.abs()).fold(0.0, f64::max);
        // What is left by rounding in the sums themselves.
        if rms <= 1e-10 * size {
            doubts.insert(0, PairsDoubt::Exact);
        }
    }
    Ok(PairsFit {
        parameters,
        powers: sought.powers(),
        rms,
        doubts,
    })
}

type Found = (Vec<Measured>, Vec<PairsDoubt>);

/// How many numbers were looked for.
fn held_none(sought: Sought<'_>, count: usize) -> usize {
    match sought {
        Sought::Ready(_) => count,
        Sought::Typed { held, .. } => count - held.iter().flatten().count(),
    }
}

fn line(pairs: &[Pair]) -> Result<Found, PairsError> {
    let found = straight(pairs, [Common::default(); 2], Neighbours::Stated)?;
    let doubts = found.doubts.iter().map(|doubt| match doubt {
        StraightDoubt::Misses => PairsDoubt::Misses,
        StraightDoubt::Linked => PairsDoubt::Linked,
        StraightDoubt::Blurred => PairsDoubt::Blurred,
    });
    Ok((vec![found.intercept, found.gradient], doubts.collect()))
}

fn together(is_stated: bool) -> Together {
    Together {
        is_stated,
        ..Together::default()
    }
}

/// Without [`Doubt::TooShort`], as separate points hide no link.
fn doubts(all: &[Doubt]) -> Vec<PairsDoubt> {
    let doubt = |doubt: &Doubt| match doubt {
        Doubt::Misses => Some(PairsDoubt::Misses),
        Doubt::Linked => Some(PairsDoubt::Linked),
        _ => None,
    };
    all.iter().filter_map(doubt).collect()
}

fn ready(model: Model, data: &[Datum], is_stated: bool) -> Result<Found, PairsError> {
    let (fit, _): (Fit, _) = fit_runs_from(model, &[data], 0.0, None, &[together(is_stated)])?;
    Ok((fit.parameters, doubts(&fit.doubts)))
}

fn typed(
    curve: &Curve,
    data: &[Datum],
    held: &[Option<f64>],
    starts: &[Option<f64>],
    is_stated: bool,
    is_wanted: &dyn Fn() -> bool,
) -> Result<Found, PairsError> {
    let points = Points {
        runs: vec![data.to_vec()],
        together: vec![together(is_stated)],
        shared: Vec::new(),
        zero: None,
        is_separate: true,
        powers: [1.0, 0.0],
    };
    let fit = fit_points(curve, &points, held, starts, is_wanted)?;
    Ok((fit.parameters, doubts(&fit.doubts)))
}

/// Fit, and fit again with what the slope makes of the uncertainties along the bottom.
fn rounds(
    sought: Sought<'_>,
    pairs: &[Pair],
    mut once: impl FnMut(&[Datum], Option<&[f64]>) -> Result<Found, PairsError>,
) -> Result<Found, PairsError> {
    let data = |sigmas: Vec<f64>| {
        let all = pairs.iter().zip(sigmas).map(|(p, sigma)| Datum {
            time: p.x.value,
            value: p.y.value,
            sigma,
        });
        all.collect::<Vec<_>>()
    };
    let mut found = once(&data(sigmas(pairs, |_| 0.0)), None)?;
    if pairs.iter().all(|p| p.x.sigma == 0.0) {
        return Ok(found);
    }
    for _ in 1..ROUNDS {
        let values: Vec<f64> = found.0.iter().map(|m| m.value).collect();
        found = once(
            &data(sigmas(pairs, |x| sought.at(&values, x))),
            Some(&values),
        )?;
    }
    if is_blurred(pairs) {
        found.1.push(PairsDoubt::Blurred);
    }
    Ok(found)
}

/// How uncertain each point is upwards, beside this curve. All alike if nobody has said.
fn sigmas(pairs: &[Pair], curve: impl Fn(f64) -> f64) -> Vec<f64> {
    let reach = |of: fn(&Pair) -> f64| {
        let ends = pairs.iter().map(of);
        let most = ends.clone().fold(f64::NEG_INFINITY, f64::max);
        most - ends.fold(f64::INFINITY, f64::min)
    };
    let step = 1e-5 * reach(|p| p.x.value);
    let of = |p: &Pair| {
        if p.x.sigma == 0.0 || step <= 0.0 {
            return p.y.sigma;
        }
        let x = p.x.value;
        let slope = (curve(x + step) - curve(x - step)) / (2.0 * step);
        // At an end the curve may have no value on one side.
        let slope = if slope.is_finite() { slope } else { 0.0 };
        p.y.sigma.hypot(slope * p.x.sigma)
    };
    // On the flat top of a curve an uncertainty sideways does nothing, and the point would
    // hold the curve fast.
    let all = believable(pairs.iter().map(of).collect());
    if all.iter().all(|sigma| *sigma > 0.0) {
        return all;
    }
    let usual = all.iter().copied().fold(0.0, f64::max);
    let up = reach(|p| p.y.value);
    let alike = match (usual > 0.0, up > 0.0) {
        (true, _) => usual,
        (false, true) => up,
        (false, false) => 1.0,
    };
    let filled = |sigma: f64| if sigma > 0.0 { sigma } else { alike };
    all.into_iter().map(filled).collect()
}

/// As for a straight line: whether the errors along the bottom are a good part of how far the
/// points are spread out there. The steps above count on a curve that is nearly straight over
/// such an error.
fn is_blurred(pairs: &[Pair]) -> bool {
    const FAR: f64 = 3.0;
    let mean = pairs.iter().map(|p| p.x.value).sum::<f64>() / pairs.len() as f64;
    let spread: f64 = pairs.iter().map(|p| (p.x.value - mean).powi(2)).sum();
    let errors: f64 = pairs.iter().map(|p| p.x.sigma.powi(2)).sum();
    spread < FAR * FAR * errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    const WANTED: &dyn Fn() -> bool = &|| true;

    fn pair(x: [f64; 2], y: [f64; 2]) -> Pair {
        Pair {
            time: 0.0,
            x: Measured::new(x[0], x[1]),
            y: Measured::new(y[0], y[1]),
        }
    }

    /// Points on `y = f(x)` that are off by as much as `noise` says along each axis, and claim
    /// `claimed`.
    fn points(
        rng: &mut Noise,
        xs: &[f64],
        noise: [f64; 2],
        claimed: [f64; 2],
        f: impl Fn(f64) -> f64,
    ) -> Vec<Pair> {
        let one = |x: &f64| {
            let off = noise.map(|sigma| sigma * rng.gaussian());
            pair([x + off[0], claimed[0]], [f(*x) + off[1], claimed[1]])
        };
        xs.iter().map(one).collect()
    }

    /// How often the 95 % interval of each number held the truth.
    fn coverage(
        sought: Sought<'_>,
        truth: &[f64],
        noise: [f64; 2],
        claimed: [f64; 2],
        xs: &[f64],
        runs: u32,
    ) -> Vec<f64> {
        let mut rng = Noise::new(11);
        let mut inside = vec![0_u32; truth.len()];
        for _ in 0..runs {
            let pairs = points(&mut rng, xs, noise, claimed, |x| sought.at(truth, x));
            let found = fit_pairs(sought, &pairs, WANTED).unwrap();
            for (count, (m, t)) in inside.iter_mut().zip(found.parameters.iter().zip(truth)) {
                *count += u32::from((m.value - t).abs() < 1.96 * m.sigma);
            }
        }
        inside
            .iter()
            .map(|n| f64::from(*n) / f64::from(runs))
            .collect()
    }

    const FEW: [f64; 7] = [0.2, 0.35, 0.5, 0.65, 0.8, 0.95, 1.1];

    #[test]
    fn intervals_hold_the_truth_with_and_without_a_stated_uncertainty() {
        const RUNS: u32 = 500;
        let root = Curve::parse("a*x^n", "x").unwrap();
        let typed = Sought::Typed {
            curve: &root,
            held: &[None; 2],
            starts: &[None; 2],
        };
        for (sought, truth, noise, claimed) in [
            // Nobody said how uncertain the points are.
            (
                Sought::Ready(Model::Line),
                &[0.3, 1.8][..],
                [0.0, 0.02],
                [0.0; 2],
            ),
            (
                Sought::Ready(Model::Parabola),
                &[0.3, 1.8, 0.5],
                [0.0, 0.02],
                [0.0; 2],
            ),
            (typed, &[2.0, 0.5], [0.0, 0.02], [0.0; 2]),
            // They did, along one axis or both.
            (
                Sought::Ready(Model::Line),
                &[0.3, 1.8],
                [0.0, 0.02],
                [0.0, 0.02],
            ),
            (
                Sought::Ready(Model::Line),
                &[0.3, 1.8],
                [0.02, 0.02],
                [0.02, 0.02],
            ),
            (typed, &[2.0, 0.5], [0.01, 0.02], [0.01, 0.02]),
            (typed, &[2.0, 0.5], [0.01, 0.0], [0.01, 0.0]),
        ] {
            let found = coverage(sought, truth, noise, claimed, &FEW, RUNS);
            println!("PASSMARK pairs {claimed:?} {truth:?}: {found:.3?}");
            // A stated ± is taken with the scatter, whichever is larger, so it holds more often.
            let most = if claimed == [0.0; 2] { 0.98 } else { 1.0 };
            let is_right = |part: &f64| (0.92..=most).contains(part);
            assert!(
                found.iter().all(is_right),
                "{truth:?} {claimed:?} {found:?}"
            );
        }
    }

    #[test]
    fn a_stated_uncertainty_keeps_lucky_points_from_looking_sure() {
        let exact = |claimed| FEW.map(|x| pair([x, 0.0], [0.3 + 1.8 * x, claimed]));
        let curve = Curve::parse("a + b*x", "x").unwrap();
        let typed = Sought::Typed {
            curve: &curve,
            held: &[None; 2],
            starts: &[None; 2],
        };
        // By hand: one over the root of the sum of squares about the mean, times the ±.
        let expected = 0.02 / (0.15_f64.powi(2) * 28.0).sqrt();
        for sought in [Sought::Ready(Model::Line), typed] {
            let found = fit_pairs(sought, &exact(0.02), WANTED).unwrap();
            assert!(found.is_known(), "{:?}", found.doubts);
            let sigma = found.parameters[1].sigma;
            assert!((sigma / expected - 1.0).abs() < 1e-6, "{sigma} {expected}");
            // With no ± anywhere, nothing can tell.
            let found = fit_pairs(sought, &exact(0.0), WANTED).unwrap();
            assert_eq!(found.doubts, [PairsDoubt::Exact]);
            assert!(!found.is_known());
        }
    }

    #[test]
    fn a_ready_curve_and_the_same_one_typed_agree() {
        let mut rng = Noise::new(2);
        let pairs = points(&mut rng, &FEW, [0.01, 0.02], [0.01, 0.02], |x| {
            1.0 + 2.0 * x * x
        });
        let curve = Curve::parse("a + b*x + c*x^2/2", "x").unwrap();
        let typed = Sought::Typed {
            curve: &curve,
            held: &[None; 3],
            starts: &[None; 3],
        };
        let typed = fit_pairs(typed, &pairs, WANTED).unwrap();
        let ready = fit_pairs(Sought::Ready(Model::Parabola), &pairs, WANTED).unwrap();
        for (a, b) in typed.parameters.iter().zip(&ready.parameters) {
            assert!((a.value - b.value).abs() < 1e-3 * b.sigma, "{a:?} {b:?}");
            assert!((a.sigma / b.sigma - 1.0).abs() < 1e-3, "{a:?} {b:?}");
        }
        assert_eq!(typed.powers, ready.powers);
        assert!((typed.rms / ready.rms - 1.0).abs() < 1e-3);
    }

    #[test]
    fn points_much_further_off_than_they_say_are_doubted() {
        let mut rng = Noise::new(6);
        let line = Sought::Ready(Model::Line);
        let off = |rng: &mut Noise, claimed| points(rng, &FEW, [0.0, 0.05], [0.0, claimed], |x| x);
        let found = fit_pairs(line, &off(&mut rng, 0.01), WANTED).unwrap();
        assert!(
            matches!(found.doubts[..], [PairsDoubt::Wide(_)]),
            "{:?}",
            found.doubts
        );
        assert!(found.is_known());
        let found = fit_pairs(line, &off(&mut rng, 0.001), WANTED).unwrap();
        assert_eq!(found.doubts, [PairsDoubt::Misses]);
        assert!(!found.is_known());
    }

    #[test]
    fn what_cannot_be_fitted_says_why() {
        let line = Sought::Ready(Model::Line);
        let two = [pair([0.0, 0.0], [0.0, 0.0]), pair([1.0, 0.0], [1.0, 0.0])];
        assert!(fit_pairs(line, &two, WANTED).is_err());
        assert!(fit_pairs(Sought::Ready(Model::Sine), &two, WANTED).is_err());
        assert!(fit_pairs(line, &[], WANTED).is_err());
        assert!(fit_pairs(Sought::Ready(Model::Exponential), &[], WANTED).is_err());
        let upright = [0.0, 1.0, 2.0, 3.0, 4.0].map(|y| pair([1.0, 0.1], [y, 0.1]));
        for model in Model::ALL {
            assert!(
                fit_pairs(Sought::Ready(model), &upright, WANTED).is_err(),
                "{model:?}"
            );
        }
    }

    /// A straight line fills in what is missing along each axis. All other curves have to do
    /// the same, or a point that lacks one ± would hold the curve fast.
    #[test]
    fn a_point_that_lacks_one_uncertainty_gets_the_usual_one() {
        let line = Curve::parse("a + b*x", "x").unwrap();
        let typed = Sought::Typed {
            curve: &line,
            held: &[None; 2],
            starts: &[None; 2],
        };
        let mut pairs: Vec<Pair> = (0..8)
            .map(|k| {
                let x = f64::from(k);
                pair([x, 0.02], [2.0 * x + 0.1 * f64::from(k % 3), 0.2])
            })
            .collect();
        let whole = fit_pairs(typed, &pairs, WANTED).unwrap().parameters;
        pairs[2].y.sigma = 0.0;
        pairs[5].x.sigma = 0.0;
        let lacking = fit_pairs(typed, &pairs, WANTED).unwrap().parameters;
        for (a, b) in whole.iter().zip(&lacking) {
            assert!((a.value - b.value).abs() < 1e-6, "{a:?} {b:?}");
            assert!((a.sigma / b.sigma - 1.0).abs() < 1e-6, "{a:?} {b:?}");
        }
    }
}
