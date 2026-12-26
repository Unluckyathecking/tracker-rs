//! Whether the contact is still found for objects that were followed. Neighbouring places
//! are off together then, which the tests of the core do not try.

use super::super::reading::Reading;
use super::count::Case;
use super::measure::{SEEDS, any};
use super::*;

/// Strongest link between the errors of neighbours that the core allows for.
const LINK: f64 = 0.85;

/// As the tests of the core ask for places with separate errors: no frame from the wrong
/// side is used, and few are lost.
#[test]
fn the_contact_of_followed_objects_is_found_and_left_out() {
    for link in [0.0, LINK] {
        let (mut missed, mut left_out, mut count) = (0, 0, 0);
        for seed in SEEDS.take(300) {
            let (case, mut noise) = any(seed);
            let case = Case {
                followed: Some(link),
                lasts: 0.0,
                ..case
            };
            let Reading { sides, .. } = reading(&case.session(&mut noise));
            count += 1;
            let Ok(sides) = sides else {
                missed += 1;
                continue;
            };
            // They touch between frames 29 and 30.
            let is_clear = sides.before.to <= 29 && sides.after.from >= 30;
            assert!(is_clear, "seed {seed}, link {link}: {sides:?}");
            left_out += sides.after.from - sides.before.to - 1;
        }
        let each = f64::from(left_out as u32) / f64::from(count - missed);
        println!("Contact, link {link}: {missed} of {count} missed, {each:.1} left out");
        assert!(
            missed <= count / 50,
            "{missed} missed with a link of {link}"
        );
        assert!(each < 2.5, "{each} left out with a link of {link}");
    }
}
