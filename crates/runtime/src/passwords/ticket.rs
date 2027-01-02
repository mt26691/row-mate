use std::sync::Arc;

use tandem_connector_api::{Connector, Session};
use tandem_core::{
    ConnectCause, ConnectError, PasswordNeed, RunError, RunId, Secret, Source, SourceConfig,
    StoreError,
};
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::keychain::{Errand, Found, GivenFor};
use super::login::{AfterTyping, Login, NotConnected, Turn, Using};
use crate::Pending;
use crate::guard::{Broke, guard};

/// The right of a run, or of the catalog, to connect to a source. Those of one source share their password: one of them
/// tries, the human is asked once, and one answer is for all.
pub(crate) struct Ticket {
    pub(super) login: Arc<Login>,
    pub(super) errands: UnboundedSender<Errand>,
    pub(super) source: Arc<Source>,
    pub(super) run: Option<RunId>,
    /// In the order in which they were taken. An answer also counts for one that has been taken and does not wait yet.
    pub(super) number: u64,
}

impl Ticket {
    pub fn source(&self) -> &Arc<Source> {
        &self.source
    }

    /// Waits for the human if it must, and for as long as it takes. Dropping it gives up, and then the next one takes
    /// its place.
    pub async fn connect(
        &self,
        connector: &Arc<dyn Connector>,
    ) -> Result<Arc<dyn Session>, NotConnected> {
        let _waiting = Waits::start(self);
        loop {
            let turn = self.login.when(|login| login.turn(self.number)).await?;
            let tried = tokio::select! {
                biased;
                end = self.login.when(|login| login.ended(self.number)) => return Err(end),
                tried = self.attempt(&turn, connector) => tried,
            };
            match tried {
                Tried::Connected(session, sent) => {
                    self.connected(&turn, sent);
                    return Ok(session);
                }
                Tried::Refused(why) => self
                    .login
                    .change(|login| login.refused(self.number, &turn, why)),
                Tried::Failed(error) => {
                    self.login
                        .change(|login| login.failed(self.number, &turn, &error));
                    return Err(NotConnected::Failed(error));
                }
                Tried::Outdated => self.login.change(|login| login.rest(self.number)),
            }
        }
    }

    async fn attempt(&self, turn: &Turn, connector: &Arc<dyn Connector>) -> Tried {
        let password = match &turn.using {
            Using::Nothing => None,
            Using::Held(password) | Using::Typed(password, _) => Some(password.clone()),
            Using::Keychain => {
                let found = tokio::select! {
                    biased;
                    // The human has typed it instead, while the keychain asks for something.
                    () = self.login.when(|login| login.is_outdated(turn.version).then_some(())) => {
                        return Tried::Outdated;
                    }
                    found = self.read() => found,
                };
                match found {
                    Ok(Some(password)) => Some(password),
                    Ok(None) => {
                        self.login
                            .change(|login| login.keychain_has_none(turn.version));
                        return Tried::Outdated;
                    }
                    // Trying without one would end as "wrong password", and the human would look for the fault there.
                    Err(_) => return Tried::Refused(PasswordNeed::NotHandedOver),
                }
            }
        };
        let to = self.source.config.clone();
        match connect(connector.clone(), to, password.clone()).await {
            Ok(session) => Tried::Connected(session, password),
            Err(RunError::Connect(error)) if error.cause == ConnectCause::WrongPassword => {
                Tried::Refused(need(error, password.is_some()))
            }
            Err(error) => Tried::Failed(error),
        }
    }

    async fn read(&self) -> Found {
        let (answer, answered) = oneshot::channel();
        let login = self.source.config.clone();
        let _ = self.errands.send(Errand::Read(login, answer));
        answered.await.unwrap_or(Err(StoreError::KeychainRefused))
    }

    fn connected(&self, turn: &Turn, sent: Option<Secret>) {
        tracing::info!(source = %self.source.id, "connected");
        self.login.change(|login| {
            let errand = match login.connected(self.number, turn, sent) {
                Some(AfterTyping::Save(save, password)) => Errand::Save {
                    save,
                    given_for: GivenFor::Known(self.source.config.clone()),
                    password,
                },
                Some(AfterTyping::Forget(when)) => Errand::Forget(when),
                None => return,
            };
            // Before anybody else can order something newer. The keychain works for as long as this exists.
            let _ = self.errands.send(errand);
        });
    }
}

enum Tried {
    /// And what was sent.
    Connected(Arc<dyn Session>, Option<Secret>),
    Refused(PasswordNeed),
    Failed(RunError),
    /// Something else is to be tried now.
    Outdated,
}

/// A server that has an opinion got something: from us, or what the connector found.
fn need(error: ConnectError, sent: bool) -> PasswordNeed {
    if sent || error.code.is_some() {
        PasswordNeed::Refused(error)
    } else {
        PasswordNeed::Missing(error)
    }
}

/// Stands among those who wait for a password, until it is dropped.
struct Waits<'a>(&'a Ticket);

impl<'a> Waits<'a> {
    fn start(ticket: &'a Ticket) -> Self {
        let (number, source) = (ticket.number, ticket.source.clone());
        ticket
            .login
            .change(|login| login.wait(number, source, ticket.run));
        Self(ticket)
    }
}

impl Drop for Waits<'_> {
    fn drop(&mut self) {
        self.0.login.change(|login| login.leave(self.0.number));
    }
}

/// In a task of its own, so that the run can still be cancelled if the connector keeps its thread.
async fn connect(
    connector: Arc<dyn Connector>,
    to: SourceConfig,
    password: Option<Secret>,
) -> Result<Arc<dyn Session>, RunError> {
    let work = guard(async move { connector.connect(&to, password.as_ref()).await });
    let connected = Pending::start(&Handle::current(), || Err(Broke), work).await;
    Ok(connected.map_err(|Broke| RunError::Broken)??)
}
