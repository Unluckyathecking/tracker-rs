//! Moments when the motion of an object changes at once.

use serde::{Deserialize, Serialize};

/// A bounce or a knock that the user marked, by the frames on either side of it.
///
/// It lies between them, so no frame has to be the bounce itself. Nothing is worked out from
/// points on both sides together. Frames in between, if there are any, belong to neither: the
/// object was touching something then, or nobody can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Bounce {
    /// The last frame before it.
    pub before: usize,
    /// The first frame after it.
    pub after: usize,
}

/// As many as one object can have. It is far more than anybody marks.
pub const MOST_BOUNCES: usize = 200;

impl Bounce {
    /// Between a frame and the next.
    pub fn after(frame: usize) -> Self {
        Self {
            before: frame,
            after: frame + 1,
        }
    }

    /// While a frame was taken. None for the first, which has nothing before it.
    pub fn during(frame: usize) -> Option<Self> {
        Some(Self {
            before: frame.checked_sub(1)?,
            after: frame + 1,
        })
    }

    /// Frames that belong to neither side.
    pub fn between(self) -> std::ops::Range<usize> {
        self.before + 1..self.after.max(self.before + 1)
    }

    /// Whether both can be marked. They may share a frame, as that is one side of each.
    pub fn is_clear_of(self, other: Self) -> bool {
        self.after <= other.before || other.after <= self.before
    }
}

/// Which part of the motion a frame is in, counting from 0. Without a bounce there is one part.
/// The frames between the two sides of a bounce are a part of their own. `bounces` are in
/// order.
pub(crate) fn part_of(bounces: &[Bounce], frame: usize) -> usize {
    let begun = bounces.partition_point(|bounce| bounce.before < frame);
    let over = bounces.partition_point(|bounce| bounce.after <= frame);
    begun + over
}

/// Whether a part is that between the two sides of a bounce. Nothing can be worked out from
/// its points, as nobody knows which of them are before the bounce and which after it.
pub(crate) fn is_inside(part: usize) -> bool {
    part % 2 == 1
}

/// What is wrong with the bounces of an object, in words.
pub(super) fn check(bounces: &[Bounce], frames: usize) -> Result<(), String> {
    super::check::need(
        bounces.len() <= MOST_BOUNCES,
        "An object has too many bounces.",
    )?;
    let is_sound = |bounce: &Bounce| bounce.before < bounce.after && bounce.after < frames;
    let in_order = bounces.windows(2).all(|two| two[0].after <= two[1].before);
    super::check::need(
        bounces.iter().all(is_sound) && in_order,
        "The bounces of an object are impossible.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_frame_is_in_one_part() {
        let bounces = [Bounce::after(3), Bounce::during(7).unwrap()];
        let parts: Vec<usize> = (0..10).map(|frame| part_of(&bounces, frame)).collect();
        // One bounce lies between two frames, so nothing is in part 1.
        assert_eq!(parts, [0, 0, 0, 0, 2, 2, 2, 3, 4, 4]);
        let inside: Vec<usize> = (0..10).filter(|frame| is_inside(parts[*frame])).collect();
        assert_eq!(inside, [7]);
        assert_eq!(part_of(&[], 5), 0);
        assert_eq!(bounces[0].between().count(), 0);
        assert_eq!(bounces[1].between(), 7..8);
    }

    #[test]
    fn two_bounces_can_share_a_frame_but_not_a_moment() {
        assert!(Bounce::after(3).is_clear_of(Bounce::after(4)));
        assert!(!Bounce::after(3).is_clear_of(Bounce::after(3)));
        assert!(!Bounce::after(3).is_clear_of(Bounce::during(4).unwrap()));
        assert_eq!(Bounce::during(0), None);
    }
}
