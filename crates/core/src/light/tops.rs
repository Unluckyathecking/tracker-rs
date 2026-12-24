//! Finding the tops of peaks in a profile, before they are measured.

use std::ops::Range;

/// The highest point of a peak.
#[derive(Clone, Copy, Debug)]
pub(super) struct Top {
    pub index: usize,
    /// First guess at the spread of its bell curve, in points.
    pub spread: f64,
}

#[derive(Debug, Default)]
pub(super) struct Found {
    pub tops: Vec<Top>,
    /// How far something must rise to be clear of the noise.
    pub least: f64,
    /// The profile stops before a peak has fallen away.
    pub at_end: bool,
    /// The brightness rises and falls evenly.
    pub fringes: bool,
    /// Most of what rises is too low to tell from noise.
    pub mostly_low: bool,
}

/// Local maxima that rise well clear of the noise.
pub(super) fn find(values: &[f64]) -> Found {
    let least = 6.0 * noise(values);
    let mut found = Found {
        least,
        ..Found::default()
    };
    let (mut low, mut i) = (0, 0);
    while i < values.len() {
        // An overexposed peak can have a flat top.
        let level = values[i];
        let same = values[i..].iter().take_while(|v| **v == level).count();
        let (first, last) = (i, i + same - 1);
        i = last + 1;
        let lower = |k: Option<usize>| k.and_then(|k| values.get(k)).is_none_or(|v| *v < level);
        if !lower(first.checked_sub(1)) || !lower(Some(last + 1)) {
            continue;
        }
        let before = lowest(values[..first].iter().rev(), level);
        let after = lowest(values[last + 1..].iter(), level);
        // At an end of the line there is no valley on that side.
        if level - before.max(after) >= least {
            let index = (first + last) / 2;
            let spread = spread(values, index, least);
            found.tops.push(Top { index, spread });
            continue;
        }
        low += 1;
        // Never higher up to the end of the line, yet hardly lower either.
        let open =
            |side: &[f64], valley: f64| level - valley < least && side.iter().all(|v| *v <= level);
        let cut = open(&values[..first], before) || open(&values[last + 1..], after);
        found.at_end |= level - before.min(after) >= least && cut;
    }
    found.fringes = repeats(values);
    found.mostly_low = low > found.tops.len();
    found
}

/// The lowest value before the next one higher than `level`.
fn lowest<'a>(values: impl Iterator<Item = &'a f64>, level: f64) -> f64 {
    values
        .take_while(|v| **v <= level)
        .fold(level, |a, b| a.min(*b))
}

/// How wide a peak is, by how far out the brightness stops falling quickly. That
/// tells a sharp line from a broad glow under it, and a slope cancels out.
fn spread(values: &[f64], top: usize, least: f64) -> f64 {
    let fall = |out: usize| {
        let sides = [top.checked_sub(out), Some(top + out)];
        let seen: Vec<f64> = sides
            .into_iter()
            .filter_map(|k| values.get(k?).copied())
            .collect();
        (!seen.is_empty()).then(|| values[top] - seen.iter().sum::<f64>() / seen.len() as f64)
    };
    let mut out = 1;
    while let (Some(near), Some(far)) = (fall(out), fall(2 * out)) {
        if near > 0.7 * least && far < 1.3 * near {
            break;
        }
        out += 1;
    }
    // A bell curve gets there at 1.8 times its spread.
    (out as f64 / 1.8).max(0.8)
}

/// Spread of the noise from point to point, from the typical bend of the curve.
/// Points two apart, because reading between pixels makes neighbours alike.
fn noise(values: &[f64]) -> f64 {
    let mut bends: Vec<f64> = values
        .windows(5)
        .map(|w| (w[0] - 2.0 * w[2] + w[4]).abs())
        .collect();
    bends.sort_by(f64::total_cmp);
    let typical = bends.get(bends.len() / 2).copied().unwrap_or(0.0);
    // Stored values are whole numbers, so there is always some error.
    const ROUNDING: f64 = 0.25;
    (typical / (0.6745 * 6.0f64.sqrt())).max(ROUNDING)
}

/// Whether the slope looks like itself again some points further on. Fringes
/// closer than about 14 points bend so sharply that `noise` takes them for noise.
fn repeats(values: &[f64]) -> bool {
    const LONGEST: usize = 20;
    let slopes: Vec<f64> = values.windows(3).map(|w| w[2] - w[0]).collect();
    let square: f64 = slopes.iter().map(|s| s * s).sum();
    let alike = |lag: usize| {
        let pairs = slopes.iter().zip(&slopes[lag..]);
        pairs.map(|(a, b)| a * b).sum::<f64>() / square
    };
    let clear = (5.0 / (slopes.len() as f64).sqrt()).max(0.3);
    // Noise is alike over up to three points, and any smooth curve up to its
    // first turn.
    (4..=LONGEST.min(slopes.len() / 3))
        .map(alike)
        .skip_while(|a| *a > 0.0)
        .any(|a| a > clear)
}

/// Tops to fit together, with the points they span.
#[derive(Debug)]
pub(super) struct Tops {
    pub tops: Vec<Top>,
    /// Those to report. The others are here so that the outer ones of these have
    /// a neighbour on both sides, without which they lean.
    pub wanted: Range<usize>,
    pub from: usize,
    pub to: usize,
}

/// Time grows with the cube of how many are fitted together, so a long row of
/// fringes is taken this many at a time.
const TOGETHER: usize = 6;

pub(super) fn groups(found: &Found, values: &[f64]) -> Vec<Tops> {
    chains(&found.tops, values.len())
        .iter()
        .flat_map(|chain| parts(chain, values, found.least))
        .collect()
}

/// Tops whose sides overlap.
struct Chain {
    tops: Vec<Top>,
    from: usize,
    to: usize,
}

fn chains(tops: &[Top], points: usize) -> Vec<Chain> {
    let mut chains: Vec<Chain> = Vec::new();
    for top in tops {
        // Out to where a bell curve meets its background, and a little more.
        let reach = ((3.6 * top.spread) as usize + 2).max(5);
        let mut chain = Chain {
            tops: vec![*top],
            from: top.index.saturating_sub(reach),
            to: (top.index + reach + 1).min(points),
        };
        while let Some(before) = chains.pop_if(|before| chain.from < before.to) {
            chain = Chain {
                tops: [before.tops, chain.tops].concat(),
                from: before.from.min(chain.from),
                to: before.to.max(chain.to),
            };
        }
        chains.push(chain);
    }
    chains
}

fn parts(chain: &Chain, values: &[f64], least: f64) -> Vec<Tops> {
    let (tops, count) = (&chain.tops, chain.tops.len());
    let each = if count <= TOGETHER + 2 {
        count
    } else {
        TOGETHER
    };
    let valley = |k: usize| {
        let between = tops[k - 1].index..tops[k].index;
        between
            .min_by(|a, b| values[*a].total_cmp(&values[*b]))
            .unwrap_or(tops[k].index)
    };
    // A rise beyond the outer tops belongs to something that is not fitted.
    let start = foot((chain.from..tops[0].index).rev(), values, least);
    let end = foot(tops[count - 1].index + 1..chain.to, values, least);
    (0..count)
        .step_by(each)
        .map(|k| {
            let (first, last) = (k.saturating_sub(1), (k + each + 1).min(count));
            Tops {
                tops: tops[first..last].to_vec(),
                wanted: k - first..(k + each).min(count) - first,
                from: if first == 0 {
                    start.unwrap_or(chain.from)
                } else {
                    valley(first)
                },
                to: if last == count {
                    end.map_or(chain.to, |low| low + 1)
                } else {
                    valley(last) + 1
                },
            }
        })
        .collect()
}

/// The lowest point on the way, if the brightness then clearly rises again.
fn foot(way: impl Iterator<Item = usize>, values: &[f64], least: f64) -> Option<usize> {
    let mut low: Option<usize> = None;
    for i in way {
        match low {
            Some(l) if values[i] > values[l] + least => return low,
            Some(l) if values[i] >= values[l] => {}
            _ => low = Some(i),
        }
    }
    None
}
