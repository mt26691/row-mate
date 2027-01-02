//! How much one agent can ask for. The human does not wait for agents, the disk does not fill up with what they do, and one
//! agent does not take the place of another.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tandem_core::ClientId;
use tokio::sync::Mutex as Turn;
use tokio::time::Instant;

/// Calls of one agent in a minute.† One that reads what the human looks at needs a few for each question.
pub(super) const A_MINUTE: usize = 120;

/// Calls of one agent that wait for their answers.†
pub(super) const AT_ONCE: usize = 8;

/// Those that were refused for it within this time have one entry in the log together.
const TOGETHER: Duration = Duration::from_secs(60);

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
pub(super) struct Limits(Arc<Mutex<HashMap<ClientId, Calls>>>);

#[derive(Default)]
struct Calls {
    /// When those of the last minute began. Never more than [`A_MINUTE`].
    recent: VecDeque<Instant>,
    at_work: usize,
    turn: Arc<Turn<()>>,
    refused: Option<Refused>,
}

struct Refused {
    until: Instant,
    times: u32,
}

/// One call too many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TooMany {
    /// When the next one gets through. `None` if that depends on the others that are at work.
    pub wait: Option<Duration>,
    /// For the first of those that are counted together: when their number is known.
    pub counted_until: Option<Instant>,
}

/// Of a call that is at work. Free again when this is dropped.
pub(super) struct Place {
    limits: Limits,
    client: ClientId,
    /// The work of one agent is done one after the other, so it never has all the threads that there are for agents.
    pub turn: Arc<Turn<()>>,
}

impl Limits {
    /// A call that is refused here does not count, so whoever waits as long as it is told gets through.
    pub fn enter(&self, client: ClientId) -> Result<Place, TooMany> {
        let now = Instant::now();
        let mut all = self.lock();
        all.retain(|_, calls| !calls.are_over(now));
        let calls = all.entry(client).or_default();
        let wait = match calls.recent.front() {
            Some(first) if calls.recent.len() >= A_MINUTE => Some(*first + MINUTE - now),
            _ => None,
        };
        if wait.is_none() && calls.at_work < AT_ONCE {
            calls.recent.push_back(now);
            calls.at_work += 1;
            return Ok(Place {
                limits: self.clone(),
                client,
                turn: calls.turn.clone(),
            });
        }
        let is_first = calls.refused.is_none();
        let refused = calls.refused.get_or_insert(Refused {
            until: now + TOGETHER,
            times: 0,
        });
        refused.times = refused.times.saturating_add(1);
        Err(TooMany {
            wait,
            counted_until: is_first.then_some(refused.until),
        })
    }

    /// How many were refused since the first one. The next one is a first one again.
    pub fn counted(&self, client: ClientId) -> u32 {
        let mut all = self.lock();
        let refused = all.get_mut(&client).and_then(|calls| calls.refused.take());
        refused.map_or(0, |refused| refused.times)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<ClientId, Calls>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Calls {
    /// Forgets what is older than a minute, and says whether nothing is left.
    fn are_over(&mut self, now: Instant) -> bool {
        while self
            .recent
            .front()
            .is_some_and(|began| now.duration_since(*began) >= MINUTE)
        {
            self.recent.pop_front();
        }
        // Work that hangs goes on without its place, and still has the turn.
        let is_done = self.at_work == 0 && Arc::strong_count(&self.turn) == 1;
        self.recent.is_empty() && is_done && self.refused.is_none()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Some(calls) = self.limits.lock().get_mut(&self.client) {
            calls.at_work -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::advance;

    const ONE: ClientId = ClientId::new(1);
    const OTHER: ClientId = ClientId::new(2);

    #[tokio::test(start_paused = true)]
    async fn whoever_waits_as_long_as_it_is_told_gets_through() {
        let limits = Limits::default();
        for _ in 0..A_MINUTE {
            limits.enter(ONE).ok().unwrap();
            advance(Duration::from_millis(100)).await;
        }
        let wait = || limits.enter(ONE).err().unwrap().wait;
        let told = wait().unwrap();
        assert_eq!(told, MINUTE - Duration::from_millis(100) * A_MINUTE as u32);
        assert!(limits.enter(OTHER).is_ok(), "that is not its fault");
        advance(told - Duration::from_millis(1)).await;
        assert_eq!(wait(), Some(Duration::from_millis(1)));
        advance(Duration::from_millis(1)).await;
        assert!(limits.enter(ONE).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_place_is_free_again_when_its_call_is_over() {
        let limits = Limits::default();
        let mut places: Vec<_> = (0..AT_ONCE).map(|_| limits.enter(ONE).ok()).collect();
        assert_eq!(limits.enter(ONE).err().unwrap().wait, None);
        assert!(limits.enter(OTHER).is_ok());
        places.pop();
        assert!(limits.enter(ONE).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn those_that_are_refused_are_counted_together() {
        let limits = Limits::default();
        let _places: Vec<_> = (0..AT_ONCE).map(|_| limits.enter(ONE).ok()).collect();
        let refuse = || limits.enter(ONE).err().unwrap().counted_until;
        let now = Instant::now();
        assert_eq!(refuse(), Some(now + TOGETHER));
        for _ in 0..1_000 {
            assert_eq!(refuse(), None);
        }
        assert_eq!(limits.counted(ONE), 1_001);
        assert_eq!(limits.counted(ONE), 0);
        advance(TOGETHER).await;
        assert_eq!(refuse(), Some(now + TOGETHER * 2));
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_kept_of_agents_that_do_not_call_any_more() {
        let limits = Limits::default();
        for client in 0..50 {
            limits.enter(ClientId::new(client)).ok().unwrap();
        }
        advance(MINUTE).await;
        limits.enter(ONE).ok().unwrap();
        assert_eq!(limits.lock().len(), 1);
    }
}
