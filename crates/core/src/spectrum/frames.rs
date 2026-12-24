//! How evenly the frames of a clip are spaced.

pub(super) fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// Time between frames, seeing past missing ones, and how far frames typically
/// lie from an even beat. Times are in order and not all the same.
pub(super) fn frame_spacing(times: &[f64]) -> (f64, f64) {
    let gaps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    let usual = median(gaps.iter().copied().filter(|g| *g > 0.0).collect());
    // Rounded times make the median a poor ruler for counting across a long gap.
    let single: Vec<f64> = gaps
        .iter()
        .copied()
        .filter(|g| (g / usual).round() == 1.0)
        .collect();
    let usual = single.iter().sum::<f64>() / single.len() as f64;
    let mut frame = 0.0;
    let mut frames = vec![0.0];
    for gap in &gaps {
        frame += (gap / usual).round();
        frames.push(frame);
    }
    let n = times.len() as f64;
    let (mean_f, mean_t) = (
        frames.iter().sum::<f64>() / n,
        times.iter().sum::<f64>() / n,
    );
    let (mut ff, mut ft) = (0.0, 0.0);
    for (f, t) in frames.iter().zip(times) {
        ff += (f - mean_f).powi(2);
        ft += (f - mean_f) * (t - mean_t);
    }
    let spacing = ft / ff;
    let square = frames.iter().zip(times).map(|(f, t)| {
        let off = t - mean_t - spacing * (f - mean_f);
        off * off
    });
    (spacing, (square.sum::<f64>() / n).sqrt())
}

#[cfg(test)]
mod tests {
    use super::frame_spacing;

    #[test]
    fn frame_spacing_sees_past_gaps_and_rounding() {
        // 240 frames a second rounded to 1 ms, with frames 50 to 80 missing.
        let times: Vec<f64> = (0..200)
            .filter(|i| !(50..80).contains(i))
            .map(|i| (f64::from(i) * 1000.0 / 240.0).round() / 1000.0)
            .collect();
        let (spacing, wander) = frame_spacing(&times);
        assert!((spacing * 240.0 - 1.0).abs() < 1e-3, "{spacing}");
        // Rounding error is even over 1 ms, so its spread is 1 / sqrt(12) ms.
        assert!(wander < 0.35e-3, "{wander}");
    }
}
