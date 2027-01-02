use tandem_core::{Command, SourceChange, SourceId};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::answers::Reply;

/// What was learned about sources and connections, in the order in which it was learned. Nobody waits for telling it, so
/// it can be told in the same moment in which it becomes true, while a lock is still held.
///
/// Has no bound, because little comes of each thing that the human does.
#[derive(Clone)]
pub(crate) struct News(UnboundedSender<Told>);

enum Told {
    News(Box<Command>),
    Everything(oneshot::Sender<()>),
}

impl News {
    /// The task ends when the last clone is gone and everything was passed on.
    pub fn new(reply: Reply) -> (Self, JoinHandle<()>) {
        let (tell, told) = mpsc::unbounded_channel();
        (Self(tell), tokio::spawn(pass_on(told, reply)))
    }

    pub fn tell(&self, news: Command) {
        // The task listens for as long as this exists.
        let _ = self.0.send(Told::News(news.into()));
    }

    pub fn about(&self, source: SourceId, change: SourceChange) {
        self.tell(Command::SourceChanged { source, change });
    }

    /// Returns when everything that was told until now stands before whatever is sent next. Waits while the interface is
    /// behind, as [`Reply::send`] does.
    pub async fn passed_on(&self) {
        let (answer, answered) = oneshot::channel();
        let _ = self.0.send(Told::Everything(answer));
        let _ = answered.await;
    }
}

async fn pass_on(mut told: UnboundedReceiver<Told>, reply: Reply) {
    while let Some(told) = told.recv().await {
        match told {
            Told::News(news) => reply.send(*news).await,
            Told::Everything(answer) => {
                let _ = answer.send(());
            }
        }
    }
}
