//! The list of filters for the clip, as it is saved, and the pictures that it makes.

use crate::model::{Effect, Maker, NoPicture, Session};
use serde::{Deserialize, Serialize};
use tracker_core::filters::{Chain, Clip, Filter, FilterError, Player};

pub const KEY: &str = "filtering";

/// As many as can be on at once.
const MOST: usize = 16;

/// The memory that they may take, in bytes, besides the pictures kept ready to show and the
/// originals. The core allows more, for a program that keeps none of those.
const ROOM: f64 = 256e6;

const TOO_LARGE: &str = "These filters need too much memory for a video of this size. Use fewer filters, or combine fewer frames.";

/// One filter in the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub filter: Filter,
    /// One that is off keeps its place and its settings.
    pub is_on: bool,
}

/// All of them, in the order in which they work.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    pub all: Vec<Change>,
}

fn clip(session: &Session) -> Clip {
    Clip {
        width: session.clip.width,
        height: session.clip.height,
        frames: session.clip.times.len(),
    }
}

fn check(filters: &[Filter], clip: Clip) -> Result<(), String> {
    match Chain::new(filters, clip) {
        Ok(chain) if chain.bytes() <= ROOM => Ok(()),
        Ok(_) | Err(FilterError::TooMuchMemory) => Err(TOO_LARGE.into()),
        Err(why) => Err(why.to_string()),
    }
}

impl Changes {
    pub fn of(session: &Session) -> Result<Self, String> {
        let changes: Self = session.part(KEY)?;
        match changes.check(clip(session)) {
            Ok(()) => Ok(changes),
            Err(_) => Err(
                "The changes to the picture in this project make no sense, so the original is shown."
                    .into(),
            ),
        }
    }

    /// Those that are on have to work together, and any that is off by itself.
    fn check(&self, clip: Clip) -> Result<(), String> {
        if self.all.len() > MOST {
            return Err(FilterError::TooManyFilters.to_string());
        }
        for change in self.all.iter().filter(|change| !change.is_on) {
            check(std::slice::from_ref(&change.filter), clip)?;
        }
        check(&self.on(), clip)
    }

    fn on(&self) -> Vec<Filter> {
        let on = self.all.iter().filter(|change| change.is_on);
        on.map(|change| change.filter.clone()).collect()
    }

    /// What to be careful about with each. One that is off has nothing to say.
    pub fn cautions(&self, session: &Session) -> Vec<Option<&'static str>> {
        let Ok(chain) = Chain::new(&self.on(), clip(session)) else {
            return vec![None; self.all.len()];
        };
        let mut each = chain.caution_of_each();
        let all = self.all.iter();
        all.map(|change| change.is_on.then(|| each.next().flatten()).flatten())
            .collect()
    }

    fn checked(self, session: &Session) -> Result<Self, String> {
        self.check(clip(session))?;
        Ok(self)
    }

    /// Change the list as one step to undo. If it would not work, nothing is changed.
    fn edit(
        session: &mut Session,
        label: &'static str,
        edit: impl FnOnce(&mut Vec<Change>),
    ) -> Result<(), String> {
        let mut changes = Self::of(session)?;
        edit(&mut changes.all);
        let changes = changes.checked(session)?;
        session.set_part(KEY, label, &changes)
    }

    /// Put another filter after the others.
    pub fn add(session: &mut Session, filter: Filter) -> Result<(), String> {
        let is_on = true;
        Self::edit(session, "adding a filter", |all| {
            all.push(Change { filter, is_on });
        })
    }

    pub fn turn(session: &mut Session, at: usize, is_on: bool) -> Result<(), String> {
        let label = if is_on {
            "turning a filter on"
        } else {
            "turning a filter off"
        };
        Self::edit(session, label, |all| {
            if let Some(change) = all.get_mut(at) {
                change.is_on = is_on;
            }
        })
    }

    pub fn swap(session: &mut Session, one: usize, other: usize) -> Result<(), String> {
        Self::edit(session, "moving a filter", |all| {
            if one.max(other) < all.len() {
                all.swap(one, other);
            }
        })
    }

    pub fn remove(session: &mut Session, at: usize) -> Result<(), String> {
        Self::edit(session, "removing a filter", |all| {
            if at < all.len() {
                all.remove(at);
            }
        })
    }

    /// While a slider is dragged. Call [`Session::settle`] after it.
    pub fn adjust(session: &mut Session, at: usize, filter: Filter) -> Result<(), String> {
        let mut changes = Self::of(session)?;
        if let Some(change) = changes.all.get_mut(at) {
            change.filter = filter;
        }
        let changes = changes.checked(session)?;
        session.adjust_part(KEY, "changing a filter", &changes)
    }

    /// `None` if nothing is on, or if the list cannot be used.
    pub fn effect(session: &Session) -> Option<Effect> {
        let filters = Self::of(session).ok()?.on();
        let clip = clip(session);
        let chain = Chain::new(&filters, clip).ok()?;
        let cautions = chain.cautions().into_iter().map(Into::into).collect();
        (!filters.is_empty()).then(|| {
            let effect = Effect::new(KEY, &filters.clone(), move || maker(&filters, clip));
            effect.with_cautions(cautions)
        })
    }
}

fn maker(filters: &[Filter], clip: Clip) -> Maker {
    let mut player = Chain::new(filters, clip).ok().map(Player::new);
    Box::new(move |frame, before| {
        let player = player.as_mut().ok_or(NoPicture::Never)?;
        let made = player.picture_with_gaps(frame, |frame| match before(frame) {
            Err(NoPicture::Never) => Ok(None),
            made => made.map(Some),
        })?;
        made.ok_or(NoPicture::Never)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Makers;
    use crate::model::testing::{FRAMES, session};
    use std::sync::Arc;
    use tracker_core::filters::{Average, Background, Combine, Levels, Negative, Object, Strobe};
    use tracker_core::image::Yuv;

    fn levels(brightness: f64) -> Filter {
        Filter::Levels(Levels {
            brightness,
            contrast: 1.0,
        })
    }

    fn negative() -> Filter {
        Filter::Negative(Negative {})
    }

    fn all(session: &Session) -> Vec<Change> {
        Changes::of(session).unwrap().all
    }

    #[test]
    fn each_change_is_one_step_to_undo() {
        let mut session = session();
        Changes::add(&mut session, levels(20.0)).unwrap();
        Changes::add(&mut session, negative()).unwrap();
        for brightness in 30..40 {
            Changes::adjust(&mut session, 0, levels(f64::from(brightness))).unwrap();
        }
        session.settle();
        Changes::swap(&mut session, 0, 1).unwrap();
        Changes::turn(&mut session, 0, false).unwrap();
        Changes::remove(&mut session, 0).unwrap();
        let steps = [1, 2, 2, 2, 2, 1, 0];
        for count in &steps[1..] {
            session.undo();
            assert_eq!(all(&session).len(), *count);
        }
        assert!(session.can_undo().is_none());
        for _ in 0..4 {
            session.redo();
        }
        let list = all(&session);
        assert_eq!(list[0].filter, negative());
        assert_eq!(list[1].filter, levels(39.0));
    }

    #[test]
    fn a_change_that_cannot_work_is_refused_with_the_reason() {
        let mut session = session();
        Changes::add(&mut session, levels(0.0)).unwrap();
        for wrong in [f64::NAN, 129.0, f64::INFINITY] {
            let why = Changes::adjust(&mut session, 0, levels(wrong)).unwrap_err();
            assert!(why.contains("Brightness"), "{why}");
        }
        for _ in 1..MOST {
            Changes::add(&mut session, negative()).unwrap();
        }
        assert!(Changes::add(&mut session, negative()).is_err());
        assert_eq!(all(&session).len(), MOST);
        assert_eq!(all(&session)[0].filter, levels(0.0));
    }

    #[test]
    fn lists_from_a_file_that_make_no_sense_are_refused_and_kept() {
        let background = |frame| {
            let object = Object::Light;
            Filter::Background(Background { frame, object })
        };
        let on = |filter| Change {
            filter,
            is_on: true,
        };
        let off = |filter| Change {
            filter,
            is_on: false,
        };
        let strobe = Filter::Strobe(Strobe {
            every: 0,
            flashes: 5,
            object: Object::Dark,
        });
        for all in [
            vec![on(levels(1e9))],
            vec![off(levels(-1e9))],
            vec![on(background(FRAMES))],
            vec![on(negative()), off(strobe)],
            vec![off(negative()); MOST + 1],
        ] {
            let mut session = session();
            session.set_part(KEY, "", &Changes { all }).unwrap();
            let before = session.project().clone();
            assert!(Changes::of(&session).is_err());
            assert!(Changes::effect(&session).is_none());
            assert!(Changes::add(&mut session, negative()).is_err());
            assert!(Changes::remove(&mut session, 0).is_err());
            assert_eq!(*session.project(), before);
        }
    }

    #[test]
    fn a_caution_stands_beside_the_filter_that_gives_it() {
        let mut session = session();
        for filter in [levels(100.0), negative(), levels(90.0)] {
            Changes::add(&mut session, filter).unwrap();
        }
        Changes::turn(&mut session, 0, false).unwrap();
        let cautions = Changes::of(&session).unwrap().cautions(&session);
        assert_eq!(
            cautions.iter().map(Option::is_some).collect::<Vec<_>>(),
            [false, false, true]
        );
        let effect = Changes::effect(&session).unwrap();
        assert_eq!(effect.cautions, [cautions[2].unwrap()]);
    }

    #[test]
    fn the_effect_has_only_what_is_on_and_in_that_order() {
        let mut session = session();
        assert!(Changes::effect(&session).is_none());
        Changes::add(&mut session, negative()).unwrap();
        Changes::add(&mut session, levels(20.0)).unwrap();
        let (width, height) = (session.clip.width, session.clip.height);
        let grey = Yuv::new(width, height, vec![100; Yuv::byte_len(width, height)]);
        let grey = Arc::new(grey.unwrap());
        let shown = |session: &Session| {
            let effect = Changes::effect(session).unwrap();
            let mut makers = Makers::new(&[effect]);
            let made = makers.picture(5, &mut |_| Ok(grey.clone().into())).unwrap();
            assert!(makers.picture(6, &mut |_| Err(NoPicture::Never)).is_err());
            made.picture.data[0]
        };
        // Black is 16 and white 235.
        assert_eq!(shown(&session), 251 - 100 + 20);
        Changes::swap(&mut session, 0, 1).unwrap();
        assert_eq!(shown(&session), 251 - 120);
        Changes::turn(&mut session, 0, false).unwrap();
        assert_eq!(shown(&session), 251 - 100);
        Changes::turn(&mut session, 1, false).unwrap();
        assert!(Changes::effect(&session).is_none());
    }

    #[test]
    fn frames_that_cannot_be_read_are_left_out_unless_they_may_still_come() {
        let mut session = session();
        let frames = 4;
        let combine = Combine::Mean;
        Changes::add(&mut session, Filter::Average(Average { frames, combine })).unwrap();
        let (width, height) = (session.clip.width, session.clip.height);
        let of = |value| Yuv::new(width, height, vec![value; Yuv::byte_len(width, height)]);
        let mut makers = Makers::new(&[Changes::effect(&session).unwrap()]);
        let mut make = |why| {
            makers.picture(5, &mut |frame| match frame {
                4 => Err(why),
                _ => Ok(Arc::new(of(100 + 10 * (frame as u8 - 2)).unwrap()).into()),
            })
        };
        // It is kept by nobody, or it would be shown later as if it were whole.
        assert_eq!(make(NoPicture::NotNow).unwrap_err(), NoPicture::NotNow);
        let made = make(NoPicture::Never).unwrap();
        assert!(made.has_gaps);
        // The mean of 100, 110 and 130.
        assert_eq!(made.picture.data[0], 113);
    }

    #[test]
    fn filters_that_would_fill_the_memory_are_refused() {
        let mean = |frames| {
            let combine = Combine::Mean;
            [Filter::Average(Average { frames, combine })]
        };
        let clip = |width, height| Clip {
            width,
            height,
            frames: 900,
        };
        assert_eq!(check(&mean(50), clip(1920, 1080)), Ok(()));
        // A 4K picture takes 12.4 MB.
        assert_eq!(check(&mean(15), clip(3840, 2160)), Ok(()));
        for frames in [25, 50] {
            let why = check(&mean(frames), clip(3840, 2160)).unwrap_err();
            assert_eq!(why, TOO_LARGE);
        }
    }
}
