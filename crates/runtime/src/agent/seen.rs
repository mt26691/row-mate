//! Tells the interface which agents have called, and how often somebody came with a token that nobody has. Collected,
//! because agents call as often as they like, and each report is work for the thread of the human.

use std::collections::BTreeMap;
use std::mem::take;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use tandem_core::{Caller, ClientId, Command, Timestamp, TokenHash};
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, sleep_until};

use crate::answers::Reply;

const BETWEEN_REPORTS: Duration = Duration::from_secs(1);

#[derive(Clone, Default)]
pub(crate) struct Seen(Arc<Shared>);

#[derive(Default)]
struct Shared {
    new: Mutex<New>,
    news: Notify,
    /// Somebody who connects an agent looks at the window and waits for its first call, so that one does not wait.
    first: Notify,
}

#[derive(Default)]
struct New {
    /// The last call of each, and with which token.
    clients: BTreeMap<ClientId, (TokenHash, Timestamp)>,
    strangers: Option<(u32, Timestamp)>,
    /// With which token each has called before.
    before: BTreeMap<ClientId, TokenHash>,
}

impl Seen {
    pub fn client(&self, id: ClientId, token: TokenHash) {
        let mut is_first = false;
        self.add(|new, now| {
            new.clients.insert(id, (token, now));
            is_first = new.before.insert(id, token) != Some(token);
        });
        if is_first {
            self.0.first.notify_one();
        }
    }

    pub fn stranger(&self) {
        self.add(|new, now| {
            let times = new.strangers.map_or(0, |(times, _)| times);
            new.strangers = Some((times.saturating_add(1), now));
        });
    }

    fn add(&self, one: impl FnOnce(&mut New, Timestamp)) {
        let mut new = self.0.new.lock().unwrap_or_else(PoisonError::into_inner);
        one(&mut new, SystemTime::now().into());
        self.0.news.notify_one();
    }

    fn take(&self) -> Vec<Caller> {
        let mut new = self.0.new.lock().unwrap_or_else(PoisonError::into_inner);
        let clients = take(&mut new.clients).into_iter();
        let clients = clients.map(|(id, (token, at))| Caller::Client { id, token, at });
        let strangers = new.strangers.take();
        let strangers = strangers.map(|(times, at)| Caller::Strangers { times, at });
        clients.chain(strangers).collect()
    }

    /// Ends with the runtime, whoever still holds this.
    pub async fn report(self, reply: Reply, mut closing: watch::Receiver<bool>) {
        let report = async {
            let mut not_before = Instant::now();
            loop {
                let news = async {
                    sleep_until(not_before).await;
                    self.0.news.notified().await;
                };
                tokio::select! {
                    () = news => {}
                    () = self.0.first.notified() => {}
                }
                // An interface that takes nothing holds up this loop, and no agent: they only leave word.
                for caller in self.take() {
                    reply.send(Command::ClientSeen(caller)).await;
                }
                not_before = Instant::now() + BETWEEN_REPORTS;
            }
        };
        tokio::select! {
            () = report => {}
            _ = closing.wait_for(|closing| *closing) => {}
        }
    }
}
