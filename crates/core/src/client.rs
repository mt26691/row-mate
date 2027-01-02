//! The agents that are connected, and everything about them that outlives the program.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{ClientId, Hidden, SourceId, SourcePolicy, StoreError, Timestamp};

/// A connected agent, which is whoever calls with its token. Two programs that share a token are one agent here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub id: ClientId,
    /// The human's name for it.
    pub name: Hidden<String>,
    pub token: TokenHash,
    /// A call from before is no answer to the question whether the command with this token was run.
    pub token_since: Timestamp,
}

/// All that is kept of a token. `runtime` makes tokens and hashes them.
///
/// Comparing two takes the same time whatever is in them, so nobody can find one byte by byte.
#[derive(Clone, Copy, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TokenHash([u8; 32]);

impl TokenHash {
    pub const fn new(hash: [u8; 32]) -> Self {
        Self(hash)
    }

    /// For the disk only.
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl PartialEq for TokenHash {
    fn eq(&self, other: &Self) -> bool {
        let pairs = self.0.iter().zip(&other.0);
        let differs = pairs.fold(0, |differs, (one, other)| {
            std::hint::black_box(differs | (one ^ other))
        });
        differs == 0
    }
}

impl fmt::Debug for TokenHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[hidden]")
    }
}

/// Who called at the port for agents, and when. The call itself says both, because it is reported later: until then, the
/// agent can have got another token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    Client {
        id: ClientId,
        /// The one that it called with.
        token: TokenHash,
        at: Timestamp,
    },
    /// With a token that nobody has: a wrong one, an old one, or one that was revoked. Nobody can tell which. Report
    /// them together, once a second at most, because a program that guesses would fill the way for everything else.
    Strangers {
        times: u32,
        /// The last one of them.
        at: Timestamp,
    },
}

/// The last calls with wrong tokens, as long as there is no minute without one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strangers {
    pub since: Timestamp,
    pub last: Timestamp,
    pub times: u32,
    /// How many in which second, for the last minute. Never more than a minute has seconds.
    recent: VecDeque<(Timestamp, u32)>,
}

impl Strangers {
    const MINUTE: Duration = Duration::from_secs(60);
    const SECOND: Duration = Duration::from_secs(1);

    pub(crate) fn with(before: Option<Self>, times: u32, at: Timestamp) -> Self {
        let before = before.filter(|before| at.since(before.last) < Self::MINUTE);
        let mut now = before.unwrap_or_else(|| Self {
            since: at,
            last: at,
            times: 0,
            recent: VecDeque::new(),
        });
        now.last = at.max(now.last);
        now.times = now.times.saturating_add(times);
        match now.recent.back_mut() {
            Some((second, before)) if at.since(*second) < Self::SECOND => {
                *before = before.saturating_add(times);
            }
            _ => now.recent.push_back((at, times)),
        }
        let last = now.last;
        now.recent
            .retain(|(second, _)| last.since(*second) < Self::MINUTE);
        now
    }

    /// How many there were in the minute before this moment.
    pub fn in_the_minute_before(&self, now: Timestamp) -> u32 {
        let recent = self.recent.iter();
        let recent = recent.filter(|(second, _)| now.since(*second) < Self::MINUTE);
        recent.fold(0, |all, (_, times)| all.saturating_add(*times))
    }
}

/// Whether agents get any answer at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentsState {
    Allowed,
    /// By the human, until they resume.
    Paused,
    /// What agents do cannot be recorded, or what they may do could not be read or cannot be saved. The work of the human
    /// goes on.
    Stopped(StoreError),
}

/// What the human has decided about agents. `Default` is what there is before the first one: nobody is connected and
/// every source is off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredAgents {
    pub paused: bool,
    pub clients: BTreeMap<ClientId, Arc<Client>>,
    /// Only for sources that somebody has touched. One that is missing is [at the start](SourcePolicy::at_first). Each says
    /// [what it was given for](SourcePolicy::given_for), and a workspace believes it for nothing else.
    pub policies: BTreeMap<SourceId, Arc<SourcePolicy>>,
}

/// Something that the human has closed to agents, and that the next start would open again, because it is not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComesBack {
    /// The human has started over, because it could not be read. So nobody can say what it is.
    WhatWasThere,
    /// It was revoked. By the name that it had.
    Client(Hidden<String>),
    /// It got a new token, and the old one would work again.
    OldToken(Hidden<String>),
    /// Agents were paused.
    AllOfThem,
    /// Agents saw more of it before.
    Source(SourceId),
}

/// Something else that the human has decided about agents, and that the next start would not know, because it is not saved.
/// It opens nothing, so this is work that is lost and no danger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forgotten {
    /// It was connected, and its token would be nobody's.
    Client(Hidden<String>),
    /// It has this name now.
    Name(Hidden<String>),
    /// Agents were paused, and are not any more.
    Resume,
    /// What agents may do with it, or a rule for its columns.
    Source(SourceId),
}

impl StoredAgents {
    /// What is closed here and would be open after the next start if that finds `stored`. `next` says what it would make of
    /// a policy: it believes none that is about something else.
    pub(crate) fn what_comes_back(
        &self,
        stored: &Self,
        next: impl Fn(SourceId, &Arc<SourcePolicy>) -> Vec<Arc<SourcePolicy>>,
    ) -> Vec<ComesBack> {
        let clients = stored.clients.values().filter_map(|then| {
            let now = self.clients.get(&then.id);
            match now {
                None => Some(ComesBack::Client(then.name.clone())),
                Some(now) if now.token != then.token => Some(ComesBack::OldToken(now.name.clone())),
                Some(_) => None,
            }
        });
        let sources = stored.policies.iter().filter(|(source, then)| {
            let now = self.policies.get(source);
            let is_closer = |now: &Arc<SourcePolicy>| {
                // Without this, each of them would be made for nothing.
                now.is_closer_than(then)
                    && next(**source, then)
                        .iter()
                        .any(|then| now.is_closer_than(then))
            };
            now.is_some_and(is_closer)
        });
        let paused = self.paused && !stored.paused;
        clients
            .chain(paused.then_some(ComesBack::AllOfThem))
            .chain(sources.map(|(source, _)| ComesBack::Source(*source)))
            .collect()
    }

    /// What else was decided here and would not hold after the next start. The same source can be in both lists.
    pub(crate) fn what_is_forgotten(
        &self,
        stored: &Self,
        next: impl Fn(SourceId, &Arc<SourcePolicy>) -> Arc<SourcePolicy>,
    ) -> Vec<Forgotten> {
        let clients = self.clients.values().filter_map(|now| {
            let name = now.name.clone();
            match stored.clients.get(&now.id) {
                None => Some(Forgotten::Client(name)),
                Some(then) => (then.name != name).then_some(Forgotten::Name(name)),
            }
        });
        let first = Arc::new(SourcePolicy::at_first());
        let sources = self.policies.iter().filter(|(source, now)| {
            let then = stored.policies.get(source);
            let then = then.map_or_else(|| first.clone(), |then| next(**source, then));
            !now.is_decided_in(&then)
        });
        let resumed = stored.paused && !self.paused;
        clients
            .chain(resumed.then_some(Forgotten::Resume))
            .chain(sources.map(|(source, _)| Forgotten::Source(*source)))
            .collect()
    }
}

/// Where [`StoredAgents`] are kept. `store` implements it and `runtime` calls it. Every call may block.
pub trait AgentStore: Send + Sync {
    /// Everything, or an error. If a single rule cannot be understood, this is an error too: nobody may take a mask that
    /// is missing for a column that is free.
    fn agents(&self) -> Result<StoredAgents, StoreError>;

    /// Brings what is stored from `before` to `now`. `before` is what was read or saved last, and `None` if that is not
    /// known. What has not changed is the same `Arc` in both.
    ///
    /// Who is connected and whether agents are paused is one step, and the policy of each source is one of its own, so a
    /// policy that is refused keeps no revoked token in the file. An error says that something of it was not saved. The
    /// policy of a source that is not stored is left out, and that is no error: there is nothing that it could open. Without
    /// a `before`, the first step takes away everything that was there, also what cannot be read. The hash of a token that
    /// is gone from `now` is gone from the file afterwards.
    fn save_agents(
        &self,
        now: &StoredAgents,
        before: Option<&StoredAgents>,
    ) -> Result<(), StoreError>;
}
