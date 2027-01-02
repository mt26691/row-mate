//! How many requests may go to Google, for each project.
//!
//! This is our own count. What a call really costs is known neither before nor after: gcloud asks again by itself when
//! pages are short, and others read the same project.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::iter;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Google allows 60 by itself, for everybody who reads the project.
const REQUESTS: u64 = 40;
/// So many of them may be for agents. What they leave is for the human.
const FOR_AGENTS: u64 = 20;
const MINUTE: Duration = Duration::from_secs(60);
/// gcloud makes one request for so many entries.
pub(crate) const ENTRIES: u64 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asker {
    Human,
    Agent,
}

/// The budgets of all projects. There is one of these in the app, because several sources can read the same project.
#[derive(Default)]
pub(crate) struct Budgets(Mutex<HashMap<String, Budget>>);

impl Budgets {
    /// Takes what a call for so many entries costs. If that much is not left, nothing is taken, and the error is the
    /// moment from which on it is, if nobody else takes it before. So ask again then.
    ///
    /// A call that costs more than a whole budget gets a whole one, or it would wait forever.
    pub(crate) fn take(
        &self,
        project: &str,
        asker: Asker,
        entries: u64,
        now: Instant,
    ) -> Result<(), Instant> {
        let requests = entries.div_ceil(ENTRIES).clamp(1, asker.most());
        let mut budgets = self.lock();
        let budget = budgets.entry(project.to_owned()).or_default();
        let free = budget.free_from(asker, requests, now);
        if free > now {
            return Err(free);
        }
        budget.calls.retain(|call| call.counts(now));
        budget.calls.push(Call {
            at: now,
            requests,
            asker,
        });
        Ok(())
    }

    /// How many requests are left for this one.
    pub(crate) fn left(&self, project: &str, asker: Asker, now: Instant) -> u64 {
        let budgets = self.lock();
        budgets
            .get(project)
            .map_or(asker.most(), |budget| budget.left(asker, now))
    }

    /// Google says that its limit is reached. gcloud has then asked several times more than we counted, and nobody knows
    /// what others do, so nothing is left for a minute.
    pub(crate) fn used_up(&self, project: &str, now: Instant) {
        let mut budgets = self.lock();
        let budget = budgets.entry(project.to_owned()).or_default();
        budget.empty_until = budget.empty_until.max(Some(now + MINUTE));
    }

    /// Nothing in here panics half way through a change.
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Budget>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Asker {
    const fn most(self) -> u64 {
        match self {
            Self::Human => REQUESTS,
            Self::Agent => FOR_AGENTS,
        }
    }
}

#[derive(Default)]
struct Budget {
    /// Never more than [`REQUESTS`], because each has cost at least one.
    calls: Vec<Call>,
    empty_until: Option<Instant>,
}

impl Budget {
    fn left(&self, asker: Asker, now: Instant) -> u64 {
        if self.empty_until.is_some_and(|until| now < until) {
            return 0;
        }
        let used = |by: &dyn Fn(&Call) -> bool| -> u64 {
            let calls = self
                .calls
                .iter()
                .filter(|call| call.counts(now) && by(call));
            calls.map(|call| call.requests).sum()
        };
        let left = REQUESTS.saturating_sub(used(&|_| true));
        match asker {
            Asker::Human => left,
            Asker::Agent => {
                let agents = used(&|call| call.asker == Asker::Agent);
                left.min(FOR_AGENTS.saturating_sub(agents))
            }
        }
    }

    /// The first moment in which so many are left, or one that is not after `now` if they are left already. Something gets
    /// free only when a call no longer counts or when the minute of Google is over.
    fn free_from(&self, asker: Asker, requests: u64, now: Instant) -> Instant {
        let ends = self.calls.iter().map(|call| call.at + MINUTE);
        let moments = iter::once(now).chain(self.empty_until).chain(ends);
        let fits = moments.filter(|at| self.left(asker, *at) >= requests);
        // There always is one: when the last call no longer counts, everything is free.
        fits.min().unwrap_or(now + MINUTE)
    }
}

struct Call {
    at: Instant,
    requests: u64,
    asker: Asker,
}

impl Call {
    fn counts(&self, now: Instant) -> bool {
        now < self.at + MINUTE
    }
}
