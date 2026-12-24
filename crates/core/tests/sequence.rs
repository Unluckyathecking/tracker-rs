//! Numbered pictures in order, with their times.

use tracker_core::sequence::{Gap, Sequence, SequenceError, natural_order};

fn names(sequence: &Sequence) -> Vec<&str> {
    sequence.names().iter().map(String::as_str).collect()
}

fn times(sequence: &Sequence) -> Vec<f64> {
    (0..sequence.frame_count())
        .map(|i| sequence.time(i))
        .collect()
}

#[test]
fn numbers_are_ordered_as_numbers() {
    let s = Sequence::new(&["img10.png", "img2.png", "IMG1.png", "img003.png"], 10.0);
    assert_eq!(
        names(&s.unwrap()),
        ["IMG1.png", "img2.png", "img003.png", "img10.png"]
    );
}

#[test]
fn natural_order_agrees_with_a_list_in_order() {
    let list = [
        "",
        "7",
        "007a",
        "12",
        "a",
        "A1",
        "a1b",
        "a2",
        "a02b",
        "a10",
        "a99999999999999999999998",
        "a99999999999999999999999",
        "b1.2",
        "b1.10",
        "\u{e9}1",
        "\u{e9}3",
    ];
    for (i, a) in list.iter().enumerate() {
        for (j, b) in list.iter().enumerate() {
            assert_eq!(natural_order(a, b), i.cmp(&j), "{a} and {b}");
        }
    }
}

#[test]
fn times_come_from_the_rate() {
    let s = Sequence::new(&["f_0.jpg", "f_1.jpg", "f_2.jpg", "f_3.jpg"], 240.0).unwrap();
    assert_eq!(times(&s), [0.0, 1.0 / 240.0, 2.0 / 240.0, 3.0 / 240.0]);
    assert_eq!(s.time(99), 3.0 / 240.0);
    assert!(s.gaps().is_empty() && s.notes().is_empty());
}

#[test]
fn a_missing_picture_leaves_a_gap_in_time() {
    let s = Sequence::new(&["p7.png", "p1.png", "p2.png", "p4.png"], 2.0).unwrap();
    assert_eq!(times(&s), [0.0, 0.5, 1.5, 3.0]);
    assert_eq!(
        s.gaps(),
        [Gap { first: 3, last: 3 }, Gap { first: 5, last: 6 }]
    );
    assert_eq!(
        s.notes(),
        ["Missing pictures: 3, 5 to 6. The times allow for them."]
    );
}

#[test]
fn a_regular_step_is_not_a_gap() {
    let s = Sequence::new(&["t100", "t110", "t120", "t150"], 1.0).unwrap();
    assert_eq!(times(&s), [0.0, 1.0, 2.0, 5.0]);
    assert_eq!(
        s.gaps(),
        [Gap {
            first: 130,
            last: 140
        }]
    );
    assert!(s.notes()[0].contains("steps of 10"));
    // Deleting alternate pictures looks the same, and would double every speed.
    let s = Sequence::new(&["1.png", "3.png", "5.png"], 30.0).unwrap();
    assert_eq!(
        s.notes(),
        [
            "The numbers go up in steps of 2, and each step is taken as one picture. If the pictures between were taken and then removed, speeds will come out 2 times too high. To put that right, divide the pictures per second by 2."
        ]
    );
}

#[test]
fn huge_gaps_cost_nothing_and_long_lists_of_them_are_cut() {
    let s = Sequence::new(&["1", "2", "18446744073709551615"], 30.0).unwrap();
    assert_eq!(s.gaps().len(), 1);
    let odd: Vec<String> = (0..20_usize)
        .map(|i| format!("x{}", i * 3 + usize::from(i % 3 == 1)))
        .collect();
    let note = &Sequence::new(&odd, 30.0).unwrap().notes()[0];
    assert!(note.contains("more gaps") && note.len() < 100, "{note}");
}

#[test]
fn only_the_changing_number_counts() {
    let s = Sequence::new(&["cam2_run07_9.tif", "cam2_run7_10.tif"], 1.0).unwrap();
    assert_eq!(times(&s), [0.0, 1.0]);
    let one = Sequence::new(&["no number.png"], 5.0).unwrap();
    assert_eq!(times(&one), [0.0]);
}

fn error(names: &[&str]) -> SequenceError {
    Sequence::new(names, 30.0).unwrap_err()
}

#[test]
fn doubtful_names_are_explained() {
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let (a, b) = pair("a01.png", "a1.png");
    assert_eq!(
        error(&["a2.png", "a1.png", "a01.png"]),
        SequenceError::Duplicate(a, b)
    );
    let (a, b) = pair("a1.png", "a1.png");
    assert_eq!(error(&["a1.png", "a1.png"]), SequenceError::Duplicate(a, b));
    for mixed in [
        ["a1.png", "b2.png"],
        ["a1.png", "a1.jpg"],
        ["a.png", "a1.png"],
    ] {
        assert!(matches!(error(&mixed), SequenceError::Mixed(..)));
    }
    let unclear = error(&["run1_1.png", "run1_2.png", "run2_1.png"]);
    assert_eq!(unclear, SequenceError::Unclear("run2_1.png".into()));
    let long = "a99999999999999999999999";
    assert_eq!(error(&["a1", long]), SequenceError::TooLong(long.into()));
    assert_eq!(error(&[]), SequenceError::Empty);
}

#[test]
fn a_rate_must_make_sense() {
    for rate in [0.0, -30.0, f64::NAN, f64::INFINITY, 1e-320] {
        let made = Sequence::new(&["1", "18446744073709551615", "2"], rate);
        assert_eq!(made, Err(SequenceError::BadRate), "{rate}");
    }
}

#[test]
fn sizes_must_match() {
    let s = Sequence::new(&["a1", "a2", "a3"], 30.0).unwrap();
    assert_eq!(s.common_size(&[(4, 3); 3]), Ok((4, 3)));
    let error = s.common_size(&[(4, 3), (4, 3), (3, 4)]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "a3 is 3 x 4, but a1 is 4 x 3. All must be the same size."
    );
    assert!(s.common_size(&[(4, 3); 2]).is_err());
}
