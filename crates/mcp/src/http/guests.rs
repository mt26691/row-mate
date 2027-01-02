//! Who is connected, and who has to go when there is no room for one more.
//!
//! Neither programs without a token nor another agent can keep an agent out. So the places are for both kinds, each agent
//! gets a part of them at most, and if all are taken, somebody goes who has more than the one that comes.

use std::cmp::Reverse;
use std::future::pending;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tandem_core::ClientId;
use tokio::sync::Notify;
use tokio::time::{Instant, sleep};

use super::PATIENCE;

/// The system gives Tandem 256 files on macOS, and databases and the window need some of them.†
const MOST: usize = 64;

/// Agents cannot have these, so there is always a place in which to show a token.†
const FOR_STRANGERS: usize = 16;

/// Of one agent, which needs a few.†
pub(super) const MOST_OF_ONE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    /// Has not shown a token that we know.
    Stranger,
    /// Is sending a request, or could send another one.
    Known(ClientId),
    /// Has sent all of it, and waits for the answer.
    Waiting(ClientId),
}

#[derive(Debug)]
struct Place {
    number: u64,
    is: Is,
    since: Instant,
    leave: Arc<Notify>,
}

#[derive(Debug, Default)]
struct Room {
    places: Vec<Place>,
    next: u64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Guests(Arc<Mutex<Room>>);

/// One connection. Its place is free when this is dropped.
#[derive(Debug)]
pub(super) struct Guest {
    number: u64,
    leave: Arc<Notify>,
    guests: Guests,
}

impl Is {
    fn client(self) -> Option<ClientId> {
        match self {
            Self::Stranger => None,
            Self::Known(client) | Self::Waiting(client) => Some(client),
        }
    }
}

impl Guests {
    /// If there is no room, the stranger that is here for longest goes.
    pub(super) fn seat(&self) -> Guest {
        let mut room = self.room();
        if room.places.len() >= MOST {
            room.send_away(|place| (place.is == Is::Stranger).then_some(place.since));
        }
        let number = room.next;
        room.next += 1;
        let leave = Arc::new(Notify::new());
        room.places.push(Place {
            number,
            is: Is::Stranger,
            since: Instant::now(),
            leave: leave.clone(),
        });
        Guest {
            number,
            leave,
            guests: self.clone(),
        }
    }

    fn room(&self) -> MutexGuard<'_, Room> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Room {
    fn now(&mut self, number: u64, is: Is) {
        // Whoever has been sent away can still be at work for a moment.
        if let Some(place) = self.places.iter_mut().find(|one| one.number == number) {
            (place.is, place.since) = (is, Instant::now());
        }
    }

    fn of(&self, client: ClientId) -> usize {
        let all = self.places.iter().filter_map(|place| place.is.client());
        all.filter(|one| *one == client).count()
    }

    /// The one with the least goes, and nobody if it is `None` for all. Says whether somebody went.
    fn send_away<K: Ord>(&mut self, goes: impl Fn(&Place) -> Option<K>) -> bool {
        let all = self.places.iter().enumerate();
        let may_go = all.filter_map(|(at, place)| Some((goes(place)?, at)));
        let Some((_, at)) = may_go.min_by(|(one, _), (other, _)| one.cmp(other)) else {
            return false;
        };
        self.places.swap_remove(at).leave.notify_one();
        true
    }

    /// Whether there is a place for one more of this client, if necessary after somebody has gone.
    fn makes_room_for(&mut self, client: ClientId) -> bool {
        let own = self.of(client);
        if own >= MOST_OF_ONE {
            let silent = |place: &Place| (place.is == Is::Known(client)).then_some(place.since);
            return self.send_away(silent);
        }
        let known = self.places.iter().filter_map(|place| place.is.client());
        let known: Vec<_> = known.collect();
        if known.len() < MOST - FOR_STRANGERS {
            return true;
        }
        let of = |client| known.iter().filter(|one| **one == client).count();
        self.send_away(|place| {
            let (waits, theirs) = match place.is {
                Is::Stranger => return None,
                Is::Known(one) if one == client => (false, own),
                // Two of the same number would take each other's places for ever.
                Is::Known(one) | Is::Waiting(one) if of(one) > own + 1 => {
                    (place.is == Is::Waiting(one), of(one))
                }
                Is::Known(_) | Is::Waiting(_) => return None,
            };
            Some((waits, Reverse(theirs), place.since))
        })
    }
}

impl Guest {
    pub(super) fn is_a_stranger(&self) {
        self.guests.room().now(self.number, Is::Stranger);
    }

    /// Has shown the token of this client. `false` if all that it may have wait for answers, or if there are more agents
    /// than places.
    pub(super) fn is(&self, client: ClientId) -> bool {
        let mut room = self.guests.room();
        let place = room.places.iter().find(|one| one.number == self.number);
        if place.is_some_and(|place| place.is.client() != Some(client)) {
            room.now(self.number, Is::Stranger);
            if !room.makes_room_for(client) {
                return false;
            }
        }
        room.now(self.number, Is::Known(client));
        true
    }

    /// Only when its request is there as a whole: what keeps something back can go like what says nothing.
    pub(super) fn waits(&self, client: ClientId) {
        self.guests.room().now(self.number, Is::Waiting(client));
    }

    pub(super) fn is_answered(&self, client: ClientId) {
        self.guests.room().now(self.number, Is::Known(client));
    }

    /// Returns when somebody else needs the room.
    pub(super) async fn must_leave(&self) {
        self.leave.notified().await;
    }

    /// Returns if the client has still to show a token when its time is over.
    pub(super) async fn never_showed_a_token(&self) {
        sleep(PATIENCE).await;
        let is_known = {
            let room = self.guests.room();
            let place = room.places.iter().find(|one| one.number == self.number);
            place.is_some_and(|place| place.is != Is::Stranger)
        };
        if is_known {
            pending().await
        }
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        let mut room = self.guests.room();
        room.places.retain(|place| place.number != self.number);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::{advance, timeout};

    use super::*;

    const ONE: ClientId = ClientId::new(1);
    const OTHER: ClientId = ClientId::new(2);

    async fn has_to_go(guest: &Guest) -> bool {
        timeout(Duration::ZERO, guest.must_leave()).await.is_ok()
    }

    /// Each of them comes a moment after the one before.
    async fn strangers(guests: &Guests, many: usize) -> Vec<Guest> {
        let mut here = vec![];
        for _ in 0..many {
            here.push(guests.seat());
            advance(Duration::from_millis(1)).await;
        }
        here
    }

    async fn of(client: ClientId, guests: &Guests, many: usize) -> Vec<Guest> {
        let here = strangers(guests, many).await;
        for guest in &here {
            assert!(guest.is(client));
            advance(Duration::from_millis(1)).await;
        }
        here
    }

    async fn gone(here: &[Guest]) -> Vec<usize> {
        let mut gone = vec![];
        for (at, guest) in here.iter().enumerate() {
            if has_to_go(guest).await {
                gone.push(at);
            }
        }
        gone
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_goes_while_there_is_room() {
        let guests = Guests::default();
        let mut here = strangers(&guests, MOST).await;
        for _ in 0..3 {
            here.remove(0);
            here.push(guests.seat());
        }
        assert!(gone(&here).await.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_stranger_takes_the_place_of_a_stranger_only() {
        let guests = Guests::default();
        let known = of(ONE, &guests, 3).await;
        known[0].waits(ONE);
        let here = strangers(&guests, 2 * MOST).await;
        assert!(gone(&known).await.is_empty());
        let newest = MOST - known.len();
        assert_eq!(gone(&here).await, Vec::from_iter(0..2 * MOST - newest));
    }

    #[tokio::test(start_paused = true)]
    async fn one_agent_has_a_part_of_the_places_and_gives_up_its_own() {
        let guests = Guests::default();
        let other = of(OTHER, &guests, 1).await;
        let here = of(ONE, &guests, MOST_OF_ONE).await;
        here[0].waits(ONE);
        // It has sent something only now.
        here[1].is_answered(ONE);
        let more = of(ONE, &guests, 2).await;
        assert_eq!(gone(&here).await, [2, 3]);

        for guest in here.iter().chain(&more) {
            guest.waits(ONE);
        }
        let last = guests.seat();
        assert!(!last.is(ONE), "all of them wait");
        assert!(gone(&other).await.is_empty());
        assert!(!has_to_go(&here[0]).await);
        drop(more);
        assert!(last.is(ONE));
    }

    /// Whoever holds back the end of a request does not wait for an answer.
    #[tokio::test(start_paused = true)]
    async fn an_agent_gets_a_place_whatever_the_others_do() {
        let guests = Guests::default();
        let mut all = vec![];
        for client in 10..13 {
            let here = of(ClientId::new(client), &guests, MOST_OF_ONE).await;
            for guest in &here {
                guest.waits(ClientId::new(client));
                advance(Duration::from_millis(1)).await;
            }
            all.push(here);
        }
        all[1][5].is_answered(ClientId::new(11));
        advance(Duration::from_millis(1)).await;

        let here = of(ONE, &guests, 1).await;
        assert_eq!(gone(&all[1]).await, [5], "it waits for nothing");
        here[0].waits(ONE);
        let mut more = of(ONE, &guests, 1).await;
        assert_eq!(gone(&all[0]).await, [0], "those with the most give");
        more.extend(here);

        // In the end nobody has so many more than another one that somebody takes one.
        for _ in 0..MOST {
            for guest in &more {
                guest.waits(ONE);
            }
            let next = guests.seat();
            if !next.is(ONE) {
                break;
            }
            more.push(next);
        }
        let fair = (MOST - FOR_STRANGERS) / 4;
        assert!((fair - 1..=fair).contains(&more.len()), "{}", more.len());
        assert!(gone(&more).await.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn another_token_on_the_same_connection_counts_for_the_other_agent() {
        let guests = Guests::default();
        let here = of(ONE, &guests, MOST_OF_ONE).await;
        assert!(here[0].is(OTHER));
        let more = of(ONE, &guests, 1).await;
        assert!(gone(&here).await.is_empty());
        assert!(gone(&more).await.is_empty());
    }
}
