//! Tells the interface which agents have called, and how often somebody came with a token that nobody has. Collected,
//! because agents call as often as they like, and each report is work for the thread of the human.

use std::collections::BTreeMap;
use std::mem::take;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use tandem_core::{Caller, ClientId, Command, Timestamp, TokenHash};
use tokio::sync::{Notify, watch};
use tokio::time::sleep;

use crate::answers::Reply;

/// Somebody who connects an agent waits for its first call, so that one is told at once.
const BETWEEN_REPORTS: Duration = Duration::from_secs(1);

#[derive(Clone, Default)]
pub(crate) struct Seen(Arc<Shared>);

#[derive(Default)]
struct Shared {
    new: Mutex<New>,
    news: Notify,
}

#[derive(Default)]
struct New {
    /// The last call of each, and with which token.
    clients: BTreeMap<ClientId, (TokenHash, Timestamp)>,
    strangers: Option<(u32, Timestamp)>,
}

impl Seen {
    pub fn client(&self, id: ClientId, token: TokenHash) {
        self.add(|new, now| {
            new.clients.insert(id, (token, now));
        });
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

    /// Ends with the runtime, whoever still holds this.
    pub async fn report(self, reply: Reply, mut closing: watch::Receiver<bool>) {
        let report = async {
            loop {
                self.0.news.notified().await;
                let new = take(&mut *self.0.new.lock().unwrap_or_else(PoisonError::into_inner));
                let clients = new.clients.into_iter();
                let clients = clients.map(|(id, (token, at))| Caller::Client { id, token, at });
                let strangers = new.strangers;
                let strangers = strangers.map(|(times, at)| Caller::Strangers { times, at });
                for caller in clients.chain(strangers) {
                    reply.send(Command::ClientSeen(caller)).await;
                }
                sleep(BETWEEN_REPORTS).await;
            }
        };
        tokio::select! {
            () = report => {}
            _ = closing.wait_for(|closing| *closing) => {}
        }
    }
}
