//! What the thread that reads the open clip should do next.

use super::tell::Teller;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use tracker_core::follow::Circle;

/// Pictures still to deliver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Show {
    pub request: u64,
    pub from: usize,
    pub to: usize,
}

pub struct Follow {
    pub start: usize,
    pub end: usize,
    pub circle: Circle,
    pub run: u32,
    pub tell: Teller,
}

pub enum Order {
    Show(Show),
    Follow(Box<Follow>),
}

#[derive(Default)]
struct State {
    /// Stays until it is done, so that following only interrupts it. The window
    /// waits for the end of its last request.
    show: Option<Show>,
    follow: Option<Box<Follow>>,
    closed: bool,
}

#[derive(Default)]
pub struct Orders {
    state: Mutex<State>,
    changed: Condvar,
}

impl Orders {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state());
        self.changed.notify_all();
    }

    /// Show these instead of any asked for before.
    pub fn show(&self, show: Show) {
        self.change(|state| state.show = Some(show));
    }

    /// Follow this before anything else. It is stopped by its ticket.
    pub fn follow(&self, follow: Follow) {
        self.change(|state| state.follow = Some(Box::new(follow)));
    }

    /// Another clip has taken the place of this one.
    pub fn close(&self) {
        self.change(|state| state.closed = true);
    }

    /// Wait for something to do. `None` once the clip is closed.
    pub fn next(&self) -> Option<Order> {
        let mut state = self.state();
        loop {
            if state.closed {
                return None;
            }
            match state.follow.take() {
                Some(follow) if follow.tell.is_current() => return Some(Order::Follow(follow)),
                // Stopped before it began.
                Some(_) | None => {}
            }
            if let Some(show) = state.show {
                return Some(Order::Show(show));
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Whether there is nothing more urgent than this request.
    pub fn still_showing(&self, request: u64) -> bool {
        let state = self.state();
        let asked = state.show.is_some_and(|show| show.request == request);
        asked && state.follow.is_none() && !state.closed
    }

    /// Go on from `frame`, if this request is interrupted.
    pub fn go_on_from(&self, request: u64, frame: usize) {
        self.change(|state| {
            if let Some(show) = state.show.as_mut().filter(|s| s.request == request) {
                show.from = show.from.max(frame);
            }
        });
    }

    /// Everything that can be shown of this request has been.
    pub fn done(&self, request: u64) {
        self.change(|state| {
            state.show.take_if(|show| show.request == request);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tell::Turn;
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use tracker_core::geom::Point;

    const FIRST: Show = Show {
        request: 1,
        from: 0,
        to: 24,
    };

    fn follow(turn: &Turn) -> Follow {
        Follow {
            start: 0,
            end: 59,
            circle: Circle::Drawn {
                centre: Point::new(1.0, 1.0),
                radius: 5.0,
            },
            run: 0,
            tell: Teller::new(turn.next(), channel().0, Arc::new(|| {})),
        }
    }

    #[test]
    fn following_interrupts_showing_but_does_not_replace_it() {
        let (orders, turn) = (Orders::default(), Turn::default());
        orders.show(FIRST);
        assert!(orders.still_showing(1));
        orders.go_on_from(1, 10);
        orders.follow(follow(&turn));
        assert!(!orders.still_showing(1));
        assert!(matches!(orders.next(), Some(Order::Follow(_))));
        let rest = Show { from: 10, ..FIRST };
        assert!(matches!(orders.next(), Some(Order::Show(show)) if show == rest));
        orders.done(1);
        assert!(!orders.still_showing(1));
    }

    #[test]
    fn a_run_stopped_before_it_began_is_passed_over() {
        let (orders, turn) = (Orders::default(), Turn::default());
        orders.show(FIRST);
        orders.follow(follow(&turn));
        turn.next();
        assert!(matches!(orders.next(), Some(Order::Show(show)) if show == FIRST));
    }

    #[test]
    fn a_newer_request_replaces_the_one_before() {
        let orders = Orders::default();
        orders.show(FIRST);
        let newer = Show {
            request: 2,
            ..FIRST
        };
        orders.show(newer);
        orders.go_on_from(1, 20);
        orders.done(1);
        assert!(!orders.still_showing(1));
        assert!(matches!(orders.next(), Some(Order::Show(show)) if show == newer));
        orders.close();
        assert!(orders.next().is_none());
    }
}
