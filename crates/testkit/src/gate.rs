use std::sync::Arc;

use tokio::sync::watch;

/// A place where something waits until the test lets it go on. Needs no clock and works in every executor.
///
/// Clones are the same gate. One that is never opened waits for ever.
#[derive(Clone)]
pub struct Gate {
    reached: Arc<watch::Sender<bool>>,
    open: Arc<watch::Sender<bool>>,
}

impl Gate {
    pub fn new() -> Self {
        Self {
            reached: Arc::new(watch::Sender::new(false)),
            open: Arc::new(watch::Sender::new(false)),
        }
    }

    /// Returns when something stands at the gate, or has passed it.
    pub async fn reached(&self) {
        until_true(&self.reached).await;
    }

    /// Lets everything through, now and later.
    pub fn open(&self) {
        self.open.send_replace(true);
    }

    pub(crate) async fn pass(&self) {
        self.reached.send_replace(true);
        until_true(&self.open).await;
    }
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

async fn until_true(signal: &watch::Sender<bool>) {
    // The only error is that the sender is gone, and we hold it.
    let _ = signal.subscribe().wait_for(|yes| *yes).await;
}
