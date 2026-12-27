use crate::tools::{clip_of, filtered, from, grain, player};
use std::sync::Arc;
use tracker_core::filters::{Chain, Clip, Filter, FilterError, Levels, Negative};
use tracker_core::image::Yuv;

fn levels(brightness: f64, contrast: f64) -> Filter {
    Filter::Levels(Levels {
        brightness,
        contrast,
    })
}

#[test]
fn an_empty_chain_gives_the_picture_back() {
    let pictures = [grain(33, 17, 1)];
    assert_eq!(filtered(&[], &pictures, 0), pictures[0]);
}

#[test]
fn filters_run_in_the_order_listed() {
    let grey = Yuv::new(2, 2, vec![100, 100, 100, 100, 128, 128]).unwrap();
    let brighter = levels(20.0, 1.0);
    let negative = Filter::Negative(Negative {});
    let first = |list: &[Filter]| filtered(list, std::slice::from_ref(&grey), 0).data[0];
    // Black is 16 and white 235, so the negative of v is 251 - v.
    assert_eq!(first(&[brighter.clone(), negative.clone()]), 131);
    assert_eq!(first(&[negative, brighter]), 171);
}

#[test]
fn a_chain_survives_being_saved() {
    let chain = Filter::examples(clip_of(&[grain(8, 8, 1)]));
    let saved = serde_json::to_string(&chain).unwrap();
    assert_eq!(serde_json::from_str::<Vec<Filter>>(&saved).unwrap(), chain);
}

#[test]
fn settings_from_a_file_are_checked() {
    let clip = Clip {
        width: 8,
        height: 8,
        frames: 3,
    };
    for saved in [
        r#"{"Levels":{"brightness":0,"contrast":0}}"#,
        r#"{"Levels":{"brightness":1e9,"contrast":1}}"#,
        r#"{"Shades":{"shadows":1.5,"highlights":0}}"#,
        r#"{"Shades":{"shadows":0,"highlights":-2}}"#,
    ] {
        let filter: Filter = serde_json::from_str(saved).unwrap();
        let error = Chain::new(&[filter], clip).err();
        assert!(
            matches!(error, Some(FilterError::OutOfRange { .. })),
            "{saved} gave {error:?}"
        );
    }
    let error = Chain::new(&[levels(f64::NAN, 1.0)], clip).err().unwrap();
    assert_eq!(error.to_string(), "Brightness must be from -128 to 128.");
    let empty = Clip { frames: 0, ..clip };
    assert_eq!(Chain::new(&[], empty).err(), Some(FilterError::NoPictures));
}

#[test]
fn wrong_pictures_and_frames_are_refused() {
    let pictures = [grain(8, 8, 1), grain(8, 6, 2)];
    let mut player = player(&[], &pictures);
    let wrong = player.picture(1, |i| from(&pictures, i));
    assert_eq!(
        wrong,
        Err(FilterError::WrongSize {
            width: 8,
            height: 6
        })
    );
    let short = |_| -> Result<_, FilterError> {
        Ok(Yuv {
            width: 8,
            height: 8,
            data: vec![0; 5],
        })
    };
    assert!(player.picture(0, short).is_err());
    let missing = player.picture(2, |i| from(&pictures, i));
    assert_eq!(missing, Err(FilterError::NoFrame));
    // None of that spoils a good frame.
    let good = player.picture(0, |i| from(&pictures, i)).unwrap();
    assert_eq!(*good, pictures[0]);
    assert_eq!(player.chain().output(), clip_of(&pictures));
}

#[test]
fn showing_a_frame_again_does_not_read_it_again() {
    let pictures = [grain(8, 8, 1)];
    let mut player = player(&[levels(5.0, 1.0)], &pictures);
    let mut reads = 0;
    for _ in 0..3 {
        let picture = player.picture(0, |i| {
            reads += 1;
            from(&pictures, i)
        });
        assert!(picture.is_ok());
    }
    assert_eq!(reads, 1);
}

#[test]
fn a_file_cannot_ask_for_endless_filters() {
    let clip = Clip {
        width: 8,
        height: 8,
        frames: 3,
    };
    let negatives = |count| vec![Filter::Negative(Negative {}); count];
    assert!(Chain::new(&negatives(16), clip).is_ok());
    let error = Chain::new(&negatives(17), clip).err().unwrap();
    assert_eq!(
        error.to_string(),
        "There are too many filters. Use at most 16."
    );
}

#[test]
fn a_chain_that_needs_too_much_memory_is_refused() {
    // 96 MB a picture, and each filter keeps the one it was given.
    let clip = Clip {
        width: 8000,
        height: 8000,
        frames: 3,
    };
    let negatives = |count| vec![Filter::Negative(Negative {}); count];
    assert!(Chain::new(&negatives(4), clip).is_ok());
    let error = Chain::new(&negatives(5), clip).err().unwrap();
    assert!(error.to_string().contains("more than 512 MB"), "{error}");
}

#[test]
fn small_steps_in_brightness_warn_like_one_large_one() {
    let clip = Clip {
        width: 8,
        height: 8,
        frames: 1,
    };
    let count = |filters: &[Filter]| Chain::new(filters, clip).unwrap().cautions().len();
    let (up, down) = (levels(20.0, 1.0), levels(-20.0, 1.0));
    let negative = Filter::Negative(Negative {});
    // White is 235, so 20 more just fits and 40 more does not.
    assert_eq!(count(std::slice::from_ref(&up)), 0);
    assert_eq!(count(&[up.clone(), up.clone()]), 1);
    // The same thing is said once.
    assert_eq!(count(&vec![up.clone(); 5]), 1);
    // A negative makes light dark, so then 20 less no longer fits.
    let lower = levels(-16.0, 1.0);
    assert_eq!(count(&[lower.clone(), negative.clone()]), 0);
    assert_eq!(count(&[lower.clone(), negative, lower]), 0);
    assert_eq!(count(std::slice::from_ref(&down)), 1);
    // Less contrast makes room.
    assert_eq!(count(&[levels(0.0, 0.5), down.clone(), down]), 0);
}

/// A setting that this version does not know could mean anything.
#[test]
fn a_filter_from_a_later_version_is_not_half_understood() {
    let clip = clip_of(&[grain(8, 8, 1)]);
    for filter in Filter::examples(clip) {
        let mut saved = serde_json::to_value(&filter).unwrap();
        let settings = saved.as_object_mut().unwrap().values_mut().next().unwrap();
        settings["later"] = 1.into();
        let read = serde_json::from_value::<Filter>(saved);
        assert!(read.is_err(), "{filter:?}");
    }
}

#[test]
fn each_filter_has_its_own_caution() {
    let clip = clip_of(&[grain(8, 8, 1)]);
    let filters = [levels(60.0, 1.0), levels(0.0, 1.0), levels(-60.0, 1.0)];
    let chain = Chain::new(&filters, clip).unwrap();
    let each: Vec<bool> = chain.caution_of_each().map(|c| c.is_some()).collect();
    // Only the first cuts anything off. The others work on what it leaves.
    assert_eq!(each, [true, false, false]);
    assert_eq!(chain.cautions().len(), 1);
}

#[test]
fn a_picture_that_is_held_elsewhere_is_not_copied() {
    let pictures = [grain(8, 8, 1)].map(Arc::new);
    let mut player = player(&[], &[grain(8, 8, 1)]);
    let same = player.picture(0, |i| Ok::<_, FilterError>(pictures[i].clone()));
    assert!(Arc::ptr_eq(&same.unwrap(), &pictures[0]));
}
