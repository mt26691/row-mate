use tandem_core::{Actor, Command, Envelope};
use tokio::sync::mpsc::{self, Permit, Receiver, Sender};

use crate::Ids;

/// Commands that may wait for the interface. When it is behind by this many, runs wait too.
const WAITING: usize = 256;

/// What came of the effects, as commands of [`Actor::System`] for [`Workspace::apply`](tandem_core::Workspace::apply).
///
/// `apply` can refuse one, because it passed a command of the human on its way. That is no fault, and nobody has to do
/// anything about it.
pub struct Answers(Receiver<Envelope>);

impl Answers {
    /// Waits for the next one, in any executor. `None` once the runtime has closed and everything was taken.
    pub async fn next(&mut self) -> Option<Envelope> {
        self.0.recv().await
    }

    /// One that is there already. So several can be applied before the screen is painted once.
    pub fn try_next(&mut self) -> Option<Envelope> {
        self.0.try_recv().ok()
    }
}

/// The other end. Clones send to the same [`Answers`].
#[derive(Clone)]
pub(crate) struct Reply {
    pub ids: Ids,
    to: Sender<Envelope>,
}

pub(crate) fn channel(ids: Ids) -> (Reply, Answers) {
    let (to, answers) = mpsc::channel(WAITING);
    (Reply { ids, to }, Answers(answers))
}

impl Reply {
    /// Waits while the interface is behind. Without an interface nobody wants to know, and that is fine.
    pub async fn send(&self, command: Command) {
        let _ = self.to.send(self.envelope(command)).await;
    }

    /// Waits for room for one more. `None` if nobody listens any more.
    pub async fn room(&self) -> Option<Permit<'_, Envelope>> {
        self.to.reserve().await.ok()
    }

    pub fn envelope(&self, command: Command) -> Envelope {
        self.ids.envelope(Actor::System, command)
    }
}
