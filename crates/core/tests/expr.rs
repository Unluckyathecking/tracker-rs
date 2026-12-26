//! Formulas against answers worked out by hand or from tables.

use std::f64::consts::{E, FRAC_PI_2, PI};
use tracker_core::expr::{Expr, MAX_LENGTH, MAX_NESTING, can_be_name, unknown_names};
use tracker_core::synth::Noise;

const NAMES: [&str; 6] = ["t", "x", "v0", "a", "T", "θ"];
const VALUES: [f64; 6] = [2.0, 3.0, 5.0, -4.0, 7.0, 0.5];

fn value(text: &str) -> f64 {
    let formula = Expr::parse(text, &NAMES).unwrap_or_else(|e| panic!("{text}: {e}"));
    formula.eval(&VALUES)
}

fn check(cases: &[(&str, f64)]) {
    for (text, wanted) in cases {
        let found = value(text);
        let near = (found - wanted).abs() <= 1e-14 * wanted.abs().max(1.0);
        assert!(near, "{text} gave {found}, not {wanted}");
    }
}

/// The position and message of the error, which must fit inside the text.
fn refusal(text: &str) -> (usize, String) {
    let error = match Expr::parse(text, &NAMES) {
        Ok(formula) => panic!("{text} was read as {formula:?}"),
        Err(error) => error,
    };
    assert!(error.at <= text.chars().count(), "{text}: {error:?}");
    (error.at, error.message)
}

#[test]
fn what_students_write_is_understood() {
    check(&[
        ("2x", 6.0),
        ("x^2", 9.0),
        ("v0*t + 0.5*a*t^2", 2.0),
        ("v0 t + 1/2*a*t^2", 2.0),
        ("2(x + 1)", 8.0),
        ("(x + 1)(x - 1)", 8.0),
        ("x(t + 1)", 9.0),
        ("4pi^2 x / T^2", 4.0 * PI * PI * 3.0 / 49.0),
        ("2x^2", 18.0),
        ("x^2 t", 18.0),
        ("x^(2)t", 18.0),
        ("2x/3", 2.0),
        (" .5 * 1e2 + 2. ", 52.0),
        ("1.5E-3", 0.0015),
        ("x**2 × t ÷ 3 − 1", 5.0),
        ("Sqrt(x + 1)", 2.0),
        ("t + T", 9.0),
        ("2θ", 1.0),
        ("2e^t", 2.0 * E * E),
    ]);
}

#[test]
fn signs_and_powers_group_as_on_paper() {
    check(&[
        ("-x^2", -9.0),
        ("(-x)^2", 9.0),
        ("-2^2", -4.0),
        ("2^-2", 0.25),
        ("2^3^2", 512.0),
        ("2^-2^2", 0.0625),
        ("2 * -x", -6.0),
        ("5 - -x", 8.0),
        ("--x", 3.0),
        ("10 - 4 - 3", 3.0),
        ("24 / 4 / 3", 2.0),
        ("24 / 4 * 3", 18.0),
        ("(-8)^3", -512.0),
    ]);
}

#[test]
fn functions_match_their_tables() {
    check(&[
        ("sin(pi/2)", 1.0),
        ("sin(30*pi/180)", 0.5),
        ("cos(π)", -1.0),
        ("tan(pi/4)", 1.0),
        ("asin(1)", FRAC_PI_2),
        ("acos(0)", FRAC_PI_2),
        ("4 atan(1)", PI),
        ("4 arctan(1)", PI),
        ("arcsin(1)", FRAC_PI_2),
        ("Arccos(0)", FRAC_PI_2),
        ("sinh(1)", (E - 1.0 / E) / 2.0),
        ("cosh(1)", (E + 1.0 / E) / 2.0),
        ("tanh(ln(3)/2)", 0.5),
        ("exp(1)", E),
        ("ln(e)", 1.0),
        ("log(1000)", 3.0),
        ("abs(a)", 4.0),
        ("sin(x)^2 + cos(x)^2", 1.0),
    ]);
}

#[test]
fn comparisons_and_if_pick_values() {
    check(&[
        ("x > 1", 1.0),
        ("x < 1", 0.0),
        ("x <= 3", 1.0),
        ("x ≥ 4", 0.0),
        ("x == 3", 1.0),
        ("x != 3", 0.0),
        ("(x > 1)*(t > 5)", 0.0),
        ("if(t < 1, 0, v0*(t - 1))", 5.0),
        ("if(t > 1, if(t > 3, 30, 20), 10)", 20.0),
        // The part not chosen may have no value.
        ("if(a < 0, 0, sqrt(a))", 0.0),
    ]);
}

#[test]
fn a_missing_value_is_never_hidden() {
    for text in [
        "1/0",
        "sqrt(a)",
        "ln(0)",
        "a^0.5",
        "0/0",
        "(0/0)^0",
        "(0/0) < 1",
        "(0/0) != 1",
        "if(0/0 > 1, 1, 2)",
        "exp(1000)",
    ] {
        assert!(!value(text).is_finite(), "{text}");
    }
    let sum = Expr::parse("t + x", &NAMES).unwrap();
    assert!(sum.eval(&[1.0]).is_nan());
}

#[test]
fn two_readings_are_refused_not_guessed() {
    for (text, at) in [
        ("1/2x", 3),
        ("1/2 x", 4),
        ("x/2(t + 1)", 3),
        ("e^2x", 3),
        ("e^2(x)", 3),
        ("e^x t", 4),
        ("e^-x t", 5),
        ("e^-2t", 4),
        ("e^-2 t", 5),
        ("x^-1 t", 5),
        ("x^+2 t", 5),
    ] {
        let (found, message) = refusal(text);
        assert_eq!(found, at, "{text}: {message}");
        assert!(message.contains("could be"), "{text}: {message}");
    }
    let names = ["x", "e3"];
    let error = Expr::parse("2e3", &names).unwrap_err();
    assert!(error.message.contains("could be"), "{error}");
}

#[test]
fn a_times_a_function_is_not_taken_for_its_inverse() {
    for (text, at, product, inverse) in [
        ("Asin(x*t)", 0, "A*sin(...)", "asin(...)"),
        ("2 + Acos(x)", 4, "A*cos(...)", "acos(...)"),
        ("ATan(x)", 0, "A*tan(...)", "atan(...)"),
        ("Asin x", 0, "A*sin(...)", "asin(...)"),
    ] {
        let (found, message) = refusal(text);
        assert_eq!(found, at, "{text}: {message}");
        assert!(message.contains(product), "{text}: {message}");
        assert!(message.contains(inverse), "{text}: {message}");
    }
    // A curve must not take it for a parameter either.
    let names = unknown_names("Asin(w*t)", &["t"]).unwrap();
    assert_eq!(names, ["w"]);
    // Nobody writes A times sine like this.
    check(&[("ASIN(1)", FRAC_PI_2), ("Sin(pi/2)", 1.0)]);
}

#[test]
fn errors_point_at_the_character_and_say_what_is_wrong() {
    for (text, at, part) in [
        ("", 0, "Type a formula"),
        ("  ", 2, "Type a formula"),
        ("x +", 3, "stops too soon"),
        ("x + * 2", 4, "missing before *"),
        ("(x + 1", 0, "never closed"),
        ("x + 1)", 5, "never opened"),
        ("()", 1, "missing before )"),
        ("x 2", 2, "missing before this number"),
        ("1,5", 1, "point for decimals"),
        ("(1,5)", 2, "point for decimals"),
        ("1.2.3", 0, "two decimal points"),
        ("1e999", 0, "too large"),
        ("sin x", 0, "sin(x)"),
        ("sin^2(x)", 0, "sin(x)^2"),
        ("sin(x, 2)", 5, "one value"),
        ("sin(x", 3, "never closed"),
        ("if(x > 1, 2)", 11, "three parts"),
        ("if(x > 1, 2, 3, 4)", 14, "three parts"),
        ("0 < x < 1", 6, "two things"),
        ("(0 < x < 1)", 7, "two things"),
        ("x = 3", 2, "=="),
        ("x²", 1, "x^2"),
        ("|x|", 0, "abs(x)"),
        ("[x]", 0, "round brackets"),
        ("x $ 2", 2, "'$'"),
        ("3 + xt", 4, "write x*t"),
        ("v0t", 0, "write v0*t"),
        ("3 + speed", 4, "You can use t, x"),
        // Counted in characters, not bytes.
        ("θ + ×", 4, "missing before *"),
    ] {
        let (found, message) = refusal(text);
        assert_eq!(found, at, "{text}: {message}");
        assert!(message.contains(part), "{text}: {message}");
    }
    let shown = Expr::parse("x $", &NAMES).unwrap_err().to_string();
    assert_eq!(shown, "'$' has no meaning here. (character 3)");
    let none: [&str; 0] = [];
    let error = Expr::parse("x", &none).unwrap_err();
    assert!(error.message.contains("Only numbers"), "{error}");
}

#[test]
fn slopes_agree_with_small_steps() {
    for text in [
        "v0*t + 0.5*a*t^2",
        "x/t - t/x",
        "x^t + t^x + 2^x",
        "a*exp(-t/x)*cos(T*t + θ)",
        "tan(θ) + asin(θ) + acos(θ)*x + atan(x)",
        "arcsin(θ) + arccos(θ)*x + arctan(x)",
        "sinh(θ) + cosh(θ) + tanh(x*θ)",
        "sqrt(x) + ln(x) + log(T) + abs(a) + abs(x)",
        "if(t < x, t^3, x^3) - -x",
        "(x > t)*x",
    ] {
        let formula = Expr::parse(text, &NAMES).unwrap();
        for (k, slope) in formula.slopes(&VALUES).into_iter().enumerate() {
            let step = |h: f64| {
                let mut moved = VALUES;
                moved[k] += h;
                formula.eval(&moved)
            };
            const H: f64 = 1e-5;
            let about = (step(H) - step(-H)) / (2.0 * H);
            let near = (slope - about).abs() < 1e-7 * about.abs().max(1.0);
            assert!(near, "{text} along {}: {slope}, not {about}", NAMES[k]);
        }
    }
}

#[test]
fn slopes_at_awkward_places_are_exact_or_absent() {
    let slope = |text: &str, x: f64, a: f64| {
        let formula = Expr::parse(text, &["x", "a"]).unwrap();
        <[f64; 2]>::try_from(formula.slopes(&[x, a])).unwrap()
    };
    // Along `a` these are fine at x = 0, though along x they are not.
    assert_eq!(slope("a*sqrt(x)", 0.0, 2.0)[1], 0.0);
    assert!(!slope("a*sqrt(x)", 0.0, 2.0)[0].is_finite());
    assert_eq!(slope("x^a", 0.0, 2.0), [0.0, 0.0]);
    assert_eq!(slope("x^2", -3.0, 0.0), [-6.0, 0.0]);
    assert_eq!(slope("x^0", 0.0, 0.0), [0.0, 0.0]);
    assert!(slope("abs(x)", 0.0, 0.0)[0].is_nan());
    assert!(slope("sqrt(x)", -1.0, 0.0)[0].is_nan());
    assert!(slope("ln(x)", -1.0, 0.0)[0].is_nan());
}

#[test]
fn hostile_text_is_refused_quickly() {
    let nested = |n: usize, open: &str, close: &str| {
        let text = format!("{}1{}", open.repeat(n), close.repeat(n));
        Expr::parse(&text, &NAMES)
    };
    for (open, close) in [("(", ")"), ("sin(", ")"), ("2^", ""), ("2^-", "")] {
        assert!(nested(MAX_NESTING - 1, open, close).is_ok(), "{open}");
        assert!(nested(MAX_NESTING, open, close).is_err(), "{open}");
        assert!(nested(200, open, close).is_err(), "{open}");
        assert!(nested(1_000_000, open, close).is_err(), "{open}");
    }
    // Signs alone do not nest.
    let signs = "-".repeat(MAX_LENGTH - 1) + "1";
    assert_eq!(value(&signs), -1.0);
    assert!(Expr::parse(&format!("-{signs}"), &NAMES).is_err());
    let long = format!("1{}", "+1".repeat(MAX_LENGTH / 2 - 1));
    assert_eq!(value(&long), (MAX_LENGTH / 2) as f64);
    let (_, message) = refusal(&"q".repeat(MAX_LENGTH));
    assert!(message.len() < 100, "{message}");
}

#[test]
fn no_jumble_of_symbols_causes_a_crash() {
    const PARTS: [&str; 30] = [
        "x", "t", "xt", "e", "pi", "sin", "if", "log", "1", "2.5", ".", "1e", "1e5", "+", "-", "*",
        "/", "^", "(", ")", "(", ")", ",", "<", ">=", "=", " ", "θ", "²", "\u{301}",
    ];
    let mut rng = Noise::new(1);
    let mut read = 0;
    for _ in 0..200_000 {
        let count = 1 + (rng.uniform() * 12.0) as usize;
        let text: String = (0..count)
            .map(|_| PARTS[(rng.uniform() * PARTS.len() as f64) as usize])
            .collect();
        match Expr::parse(&text, &NAMES) {
            Ok(formula) => {
                formula.eval(&VALUES);
                assert_eq!(formula.slopes(&VALUES).len(), NAMES.len());
                read += 1;
            }
            Err(error) => {
                assert!(error.at <= text.chars().count(), "{text}: {error:?}");
                assert!(error.message.ends_with('.'), "{text}: {error:?}");
            }
        }
    }
    assert!(read > 1000, "only {read} made sense");
}

#[test]
fn unknown_names_become_parameters() {
    let found = |text: &str| unknown_names(text, &["t"]).unwrap();
    assert_eq!(found("A*sin(w*t + p) + c + A"), ["A", "w", "p", "c"]);
    assert_eq!(found("pi*t + e^t + if(t > 1, 2, k)"), ["k"]);
    assert!(found("2t").is_empty());
    assert_eq!(unknown_names("a + $", &["t"]).unwrap_err().at, 4);
    let formula = Expr::parse("a*t", &["t", "a", "b"]).unwrap();
    assert_eq!(
        [0, 1, 2, 3].map(|k| formula.uses(k)),
        [true, true, false, false]
    );
}

#[test]
fn likely_slips_do_not_become_parameters() {
    for (text, at, part) in [
        ("0.5*at^2", 4, "write a*t"),
        ("v0t + c", 0, "write v0*t"),
        ("log10(t) + c", 0, "no function called log10"),
        ("k (t - 1)", 0, "write k*(...)"),
        ("Aexp(-k*t)", 0, "write A*exp(...)"),
        ("Aarctan(k*t)", 0, "write A*arctan(...)"),
        ("a*t^2 + d*t + e", 14, "2.718"),
        ("e*t", 0, "2.718"),
    ] {
        let error = unknown_names(text, &["t"]).unwrap_err();
        assert_eq!(error.at, at, "{text}: {error}");
        assert!(error.message.contains(part), "{text}: {error}");
    }
    let found = |text: &str| unknown_names(text, &["t"]).unwrap();
    assert_eq!(found("t0 + a*sqrt(t)*e^(-k*t)"), ["t0", "a", "k"]);
    assert_eq!(found("A*arctan(k*t)"), ["A", "k"]);
    // An `e` that the caller knows is an ordinary name.
    assert!(unknown_names("e*t", &["t", "e"]).unwrap().is_empty());
}

#[test]
fn a_name_that_only_ends_like_the_variable_is_a_name() {
    let run = |text: &str, variable: &str| unknown_names(text, &[variable]);
    for (variable, names) in [
        ("t", "offset height start constant shift amount rent v_exit"),
        ("x", "max index_x flux prefix"),
    ] {
        for name in names.split(' ') {
            let found = run(&format!("{name} + a*{variable}"), variable).unwrap();
            assert_eq!(found, [name, "a"]);
        }
    }
    for (variable, befores) in [
        ("t", "a A v0 v_0 v_ k12 ω omega Omega lambda pi mu"),
        ("x", "a v0 v_0 k theta"),
    ] {
        for before in befores.split(' ') {
            let error = run(&format!("2*{before}{variable}"), variable).unwrap_err();
            let advice = format!("write {before}*{variable}.");
            assert_eq!(error.at, 2, "{error}");
            assert!(error.message.contains(&advice), "{error}");
        }
    }
    // There is no such function, so it cannot be used as one.
    assert!(run("max(x)", "x").is_err());
}

#[test]
fn a_name_is_one_word_that_means_nothing_yet() {
    for name in ["m", "KE", "v_0", "Kinetic_energy", "θ", "x2", "E"] {
        assert!(can_be_name(name), "{name}");
        assert!(Expr::parse(name, &[name]).is_ok(), "{name}");
    }
    let long = "a".repeat(MAX_LENGTH + 1);
    for name in [
        "", " ", " m", "m ", "a b", "2x", "x+1", "pi", "e", "sin", "Sqrt", "if", "=m", &long,
    ] {
        assert!(!can_be_name(name), "{name}");
    }
}
