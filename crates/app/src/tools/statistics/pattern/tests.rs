use super::*;
use tracker_core::stats::summarise;
use tracker_core::synth::Noise;

const SIGMA: f64 = 0.02;

fn found(readings: &[Reading]) -> Pattern {
    pattern(readings, &summarise(readings).unwrap(), None)
}

fn separate(values: &[f64]) -> Vec<Reading> {
    let reading = |(source, value): (usize, &f64)| Reading::new(*value, SIGMA, source);
    values.iter().enumerate().map(reading).collect()
}

fn linked(values: &[f64]) -> Vec<Reading> {
    let reading = |value: &f64| Reading::linked(*value, SIGMA, 0);
    values.iter().map(reading).collect()
}

/// Errors that each keep this much of the one before.
fn errors(noise: &mut Noise, count: usize, keep: f64) -> Vec<f64> {
    let mut last = noise.gaussian();
    let mut next = || {
        let now = last;
        last = keep * last + (1.0 - keep * keep).sqrt() * noise.gaussian();
        SIGMA * now
    };
    (0..count).map(|_| next()).collect()
}

/// How many of a thousand steady things are said to do this.
fn often(count: usize, keep: f64, make: fn(&[f64]) -> Vec<Reading>, what: Pattern) -> usize {
    let mut noise = Noise::new(7);
    let mut is_so = || found(&make(&errors(&mut noise, count, keep))) == what;
    (0..1000).filter(|_| is_so()).count()
}

#[test]
fn a_steady_value_hardly_ever_seems_to_change() {
    for count in [2, 3, 5, 10, 60, 300] {
        let changes = often(count, 0.0, separate, Pattern::Changes);
        assert!(changes <= 5, "{count} separate: {changes}");
        for keep in [0.0, 0.5, 0.85, 0.97] {
            let changes = often(count, keep, linked, Pattern::Changes);
            assert!(changes <= 5, "{count} linked by {keep}: {changes}");
        }
    }
}

/// The standard error is only for values with nothing to link them.
#[test]
fn a_link_that_shows_takes_the_standard_error_away() {
    for count in [10, 60] {
        let wrong = often(count, 0.0, separate, Pattern::SeenLinked);
        assert!(wrong <= 15, "{count}: {wrong}");
    }
    let seen = often(60, 0.8, separate, Pattern::Separate);
    assert!(seen <= 20, "{seen}");
    assert_eq!(often(60, 0.0, linked, Pattern::Linked), 1000);
}

#[test]
fn what_moves_far_changes_whichever_way_it_goes() {
    let ways: [fn(f64) -> f64; 4] = [
        |t| t,
        |t| -t * t,
        |t| (20.0 * t).sin(),
        |t| if t < 0.5 { 0.0 } else { 1.0 },
    ];
    for way in ways {
        let values: Vec<f64> = (0..60).map(|i| way(f64::from(i) / 60.0)).collect();
        assert_eq!(found(&separate(&values)), Pattern::Changes);
        assert_eq!(found(&linked(&values)), Pattern::Changes);
    }
    for few in [&[0.0, 1.0][..], &[0.0, 1.0, 4.0], &[3.0, 2.0, 1.0, -5.0]] {
        assert_eq!(found(&separate(few)), Pattern::Changes, "{few:?}");
        assert_eq!(found(&linked(few)), Pattern::Changes, "{few:?}");
    }
}

#[test]
fn one_bad_point_or_a_real_scatter_is_not_a_change() {
    let mut values = vec![0.0; 40];
    values[17] = 5.0;
    assert_eq!(found(&separate(&values)), Pattern::Separate);
    assert_eq!(found(&linked(&values)), Pattern::Linked);
    let mut noise = Noise::new(3);
    let far: Vec<f64> = (0..60).map(|_| noise.gaussian()).collect();
    assert_eq!(found(&separate(&far)), Pattern::Separate);
    assert_eq!(found(&linked(&far)), Pattern::Linked);
}

/// Where the line puts the ends this far apart, the others lie evenly between.
#[test]
fn a_sure_drift_counts_once_it_makes_up_much_of_the_spread() {
    let values = errors(&mut Noise::new(5), 60, 0.0);
    let readings = linked(&values);
    let summary = summarise(&readings).unwrap();
    let whole = 12f64.sqrt() * summary.deviation.clone().unwrap().value;
    let found = |drift| pattern(&readings, &summary, drift);
    assert_eq!(found(None), Pattern::Linked);
    assert_eq!(found(Some(0.3 * whole)), Pattern::Linked);
    assert_eq!(found(Some(-0.7 * whole)), Pattern::Changes);
}

#[test]
fn values_that_are_all_the_same_have_no_pattern() {
    assert_eq!(found(&separate(&[1.0; 5])), Pattern::Separate);
    assert_eq!(found(&linked(&[1.0; 5])), Pattern::Linked);
}
