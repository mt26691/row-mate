//! Who is connected, and who has to go when there is no room for one more.

use std::future::pending;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use tokio::sync::Notify;
use tokio::time::{Instant, sleep};

use super::PATIENCE;

/// The system gives Tandem 256 files on macOS, and databases and the window need some of them. An agent needs a few.†
const MOST: usize = 64;

/// In the order in which they have to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Is {
    /// Has not shown a token that we know.
    Stranger,
    /// Could send another request.
    Silent,
    /// Waits for an answer, and never has to go.
    Waiting,
}

/// One connection.
#[derive(Debug)]
pub(super) struct Guest {
    is: Mutex<(Is, Instant)>,
    leave: Notify,
}

#[derive(Default)]
pub(super) struct Guests(Vec<Weak<Guest>>);

impl Guest {
    fn new() -> Self {
        Self {
            is: Mutex::new((Is::Stranger, Instant::now())),
            leave: Notify::new(),
        }
    }

    pub(super) fn now(&self, is: Is) {
        *self.is.lock().unwrap_or_else(PoisonError::into_inner) = (is, Instant::now());
    }

    fn is(&self) -> (Is, Instant) {
        *self.is.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns when somebody else needs the room.
    pub(super) async fn must_leave(&self) {
        self.leave.notified().await;
    }

    /// Returns if the client has still to show a token when its time is over.
    pub(super) async fn never_showed_a_token(&self) {
        sleep(PATIENCE).await;
        if self.is().0 != Is::Stranger {
            pending().await
        }
    }
}

impl Guests {
    /// `None` if all others wait for answers. Otherwise one of them goes, if that is necessary: the stranger that is here
    /// for longest, and a known client only if there is no stranger.
    pub(super) fn seat(&mut self) -> Option<Arc<Guest>> {
        self.0.retain(|guest| guest.strong_count() > 0);
        if self.0.len() >= MOST {
            let all = self.0.iter().enumerate();
            let here = all.filter_map(|(at, guest)| Some((at, guest.upgrade()?)));
            let may_go = here.filter(|(_, guest)| guest.is().0 != Is::Waiting);
            let (at, goes) = may_go.min_by_key(|(_, guest)| guest.is())?;
            goes.leave.notify_one();
            self.0.swap_remove(at);
        }
        let guest = Arc::new(Guest::new());
        self.0.push(Arc::downgrade(&guest));
        Some(guest)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::{advance, timeout};

    use super::*;

    async fn has_to_go(guest: &Guest) -> bool {
        timeout(Duration::ZERO, guest.must_leave()).await.is_ok()
    }

    async fn full() -> (Guests, Vec<Arc<Guest>>) {
        let mut guests = Guests::default();
        let mut here = vec![];
        for _ in 0..MOST {
            here.push(guests.seat().unwrap());
            advance(Duration::from_millis(1)).await;
        }
        (guests, here)
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_goes_while_there_is_room() {
        let (mut guests, mut here) = full().await;
        for _ in 0..3 {
            here.remove(0);
            here.push(guests.seat().unwrap());
        }
        for guest in &here {
            assert!(!has_to_go(guest).await);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_oldest_stranger_goes_first_then_the_client_that_is_silent_for_longest() {
        let (mut guests, mut here) = full().await;
        // The first two are known, and the second has just been answered.
        here[0].now(Is::Silent);
        here[2].now(Is::Waiting);
        advance(Duration::from_millis(1)).await;
        here[1].now(Is::Silent);

        for stranger in 3..MOST {
            here.push(guests.seat().unwrap());
            here.last().unwrap().now(Is::Waiting);
            assert!(has_to_go(&here[stranger]).await, "{stranger}");
        }
        assert!(!has_to_go(&here[0]).await);
        here.push(guests.seat().unwrap());
        here.last().unwrap().now(Is::Waiting);
        assert!(has_to_go(&here[0]).await);
        here.push(guests.seat().unwrap());
        here.last().unwrap().now(Is::Waiting);
        assert!(has_to_go(&here[1]).await);

        assert!(guests.seat().is_none());
        assert!(!has_to_go(&here[2]).await);
    }
}
