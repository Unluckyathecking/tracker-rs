//! Which waves a clip needs, found one at a time.

use super::MOST_PEAKS;
use super::clip::{CYCLE, Clip, Fitted, Level, Model, Wave};

/// An oscillation that does not keep steady looks like a strong wave with weak
/// ones beside it. This is how far away and how weak they can be.
const BESIDE: f64 = 5.0 * CYCLE;
const WEAK: f64 = 0.25;

pub(super) struct Search {
    pub fitted: Fitted,
    /// Turns of waves that are not steady, in a way that the fit cannot follow.
    pub unsteady: Vec<f64>,
    /// There are more waves than are looked for.
    pub full: bool,
}

/// Make whichever change explains most of what is left, refit everything, and
/// stop when no change does better than luck. Nothing if the answer is not wanted any more.
pub(super) fn search(
    clip: &Clip,
    mut fitted: Fitted,
    is_wanted: &dyn Fn() -> bool,
) -> Option<Search> {
    let mut unsteady: Vec<f64> = Vec::new();
    loop {
        let Changes { best, crowded } = changes(clip, &fitted, &unsteady, is_wanted)?;
        let full = best
            .as_ref()
            .is_some_and(|b| b.model.waves.len() > MOST_PEAKS);
        match (best, crowded) {
            (Some(best), _) if !full => fitted = best,
            // Look again, away from the wave that is not steady.
            (None, Some(turn)) if unsteady.iter().all(|t| (t - turn).abs() > CYCLE) => {
                unsteady.push(turn);
                fitted = without_weak(clip, fitted, turn);
            }
            _ => {
                return Some(Search {
                    fitted,
                    unsteady,
                    full,
                });
            }
        }
    }
}

struct Changes {
    best: Option<Fitted>,
    /// Turn of a wave that would need others too close to tell from it.
    crowded: Option<f64>,
}

fn changes(
    clip: &Clip,
    fitted: &Fitted,
    unsteady: &[f64],
    is_wanted: &dyn Fn() -> bool,
) -> Option<Changes> {
    let mut sound = Vec::new();
    // The best change that is not to be trusted, and the wave it is about.
    let mut crowded: Option<(f64, f64)> = None;
    for option in options(clip, fitted, unsteady) {
        if !is_wanted() {
            return None;
        }
        let Some(fuller) = clip.fit(&option) else {
            continue;
        };
        if !clip.is_real(fitted, &fuller) || !is_sound(&fuller.model) {
            continue;
        }
        let chi2 = fuller.solved.chi2;
        let grew = fuller.model.waves.len() > fitted.model.waves.len();
        let strong = if grew {
            overshadowed(clip, &fuller)
        } else {
            None
        };
        let fades = strong.is_some_and(|k| fuller.model.waves[k].fade.is_some());
        let turn = strong.map(|k| fuller.model.waves[k].turn);
        let close = too_close(&fuller.model).map(|turn| strongest(clip, fitted, turn));
        match close.or(turn.filter(|_| fades)) {
            Some(turn) if crowded.is_none_or(|(_, least)| chi2 < least) => {
                crowded = Some((turn, chi2));
            }
            Some(_) => {}
            None => sound.push((fuller, turn)),
        }
    }
    let trusted = |(fuller, strong): &(Fitted, Option<f64>)| match (strong, crowded) {
        (Some(strong), Some((turn, chi2))) => {
            (strong - turn).abs() > CYCLE || fuller.solved.chi2 < chi2
        }
        _ => true,
    };
    let best = sound
        .into_iter()
        .filter(trusted)
        .map(|(fuller, _)| fuller)
        .min_by(|a, b| a.solved.chi2.total_cmp(&b.solved.chi2));
    Some(Changes {
        best,
        crowded: crowded.map(|(turn, _)| turn),
    })
}

/// The much stronger wave that the newest one stands beside, if any.
fn overshadowed(clip: &Clip, fitted: &Fitted) -> Option<usize> {
    let waves = &fitted.model.waves;
    let newest = waves.len() - 1;
    let size = |k: usize| clip.part(fitted, k).norm();
    (0..newest)
        .filter(|k| (waves[*k].turn - waves[newest].turn).abs() < BESIDE)
        .find(|k| size(newest) < WEAK * size(*k))
}

/// Turn of a wave that the clip is too short to separate from another.
fn too_close(model: &Model) -> Option<f64> {
    let mut turns: Vec<f64> = model.waves.iter().map(|w| w.turn).collect();
    turns.sort_by(f64::total_cmp);
    let pair = turns.windows(2).find(|w| w[1] - w[0] < CYCLE)?;
    Some(pair[0])
}

/// Turn of the strongest wave around `turn`, which is the one to name.
fn strongest(clip: &Clip, fitted: &Fitted, turn: f64) -> f64 {
    let size = |k: &usize| clip.part(fitted, *k).norm();
    let waves = &fitted.model.waves;
    (0..waves.len())
        .filter(|k| (waves[*k].turn - turn).abs() < BESIDE)
        .max_by(|a, b| size(a).total_cmp(&size(b)))
        .map_or(turn, |k| waves[k].turn)
}

/// Drop the weak waves beside one that turned out not to be steady. They only
/// patch up its shape.
fn without_weak(clip: &Clip, fitted: Fitted, turn: f64) -> Fitted {
    let waves = &fitted.model.waves;
    let size = |k: usize| clip.part(&fitted, k).norm();
    let beside = |k: &usize| (waves[*k].turn - turn).abs() < BESIDE;
    let most = (0..waves.len())
        .filter(beside)
        .map(size)
        .fold(0.0, f64::max);
    let kept: Vec<Wave> = (0..waves.len())
        .filter(|k| !beside(k) || size(*k) >= WEAK * most)
        .map(|k| waves[k])
        .collect();
    if kept.len() == waves.len() {
        return fitted;
    }
    let plainer = Model {
        waves: kept,
        ..fitted.model
    };
    clip.fit(&plainer).unwrap_or(fitted)
}

/// Ways to explain more: a curved drift, a wave that dies away, another wave.
fn options(clip: &Clip, fitted: &Fitted, unsteady: &[f64]) -> Vec<Model> {
    const MOST_CURVED: usize = 3;
    const CANDIDATES: usize = 3;
    let model = &fitted.model;
    let mut options = Vec::new();
    if model.degree < MOST_CURVED {
        options.push(Model {
            degree: model.degree + 1,
            ..model.clone()
        });
    }
    for k in 0..model.waves.len() {
        if model.waves[k].fade.is_none() {
            let mut fading = model.clone();
            fading.waves[k].fade = Some(0.0);
            options.push(fading);
        }
    }
    let levels = clip.scan(&fitted.solved.left, model.degree);
    let clear = |level: &Level| unsteady.iter().all(|t| (t - level.turn).abs() > BESIDE);
    for level in summits(&levels).into_iter().filter(clear).take(CANDIDATES) {
        let mut more = model.clone();
        more.waves.push(Wave {
            turn: truest(clip, fitted, level),
            fade: None,
        });
        options.push(more);
    }
    options
}

/// Local maxima, highest first.
pub(super) fn summits(levels: &[Level]) -> Vec<Level> {
    let gain = |i: Option<usize>| i.and_then(|i| levels.get(i)).map_or(0.0, |l| l.gain);
    let mut tops: Vec<Level> = (0..levels.len())
        .filter(|i| {
            let here = gain(Some(*i));
            here > gain(i.checked_sub(1)) && here >= gain(Some(i + 1))
        })
        .map(|i| levels[i])
        .collect();
    tops.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    tops
}

/// Twice the log of 20: a frequency worse than another by this much, in units of
/// the noise, is 20 times less likely.
pub(super) const UNLIKELY: f64 = 6.0;

/// With uneven frame times, a fast sine fits better than its slow copy does.
fn truest(clip: &Clip, fitted: &Fitted, level: Level) -> f64 {
    if !clip.uneven {
        return level.turn;
    }
    let best = clip
        .copies(level.turn)
        .into_iter()
        .filter_map(|copy| clip.near(&fitted.solved.left, fitted.model.degree, copy))
        .max_by(|a, b| a.gain.total_cmp(&b.gain));
    match best {
        Some(copy) => {
            let noise = (fitted.solved.chi2 - copy.gain) / fitted.freedom as f64;
            if copy.gain - level.gain > UNLIKELY * noise {
                copy.turn
            } else {
                level.turn
            }
        }
        None => level.turn,
    }
}

/// Refining must not slide below one cycle, or into a spike at one end.
fn is_sound(model: &Model) -> bool {
    model
        .waves
        .iter()
        .all(|w| w.turn >= CYCLE && w.fade.is_none_or(|fade| fade.abs() < 10.0))
}
