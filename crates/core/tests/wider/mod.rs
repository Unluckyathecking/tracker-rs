//! Lab: the same tests with a circle that is a little too large.

use tracker_core::track::Object;

/// As many times larger as `WIDER` says, or as it is. The program leaves small ones alone.
pub fn wider(object: Object) -> Object {
    if object.radius < 14.0 {
        return object;
    }
    let times = std::env::var("WIDER").map_or(1.0, |times| times.parse().unwrap());
    Object {
        radius: times * object.radius,
        ..object
    }
}
