use std::io;
use std::time::Duration;

use tokio::runtime::{Builder, Handle, Runtime as Tokio};
use tokio::time::timeout;

use crate::Closer;

/// How long quitting may take, when a server or the keychain does not answer.
const LAST_WORK: Duration = Duration::from_secs(2);

/// The threads for everything that is not the interface. One per program.
///
/// Dropping it ends what still runs and waits for nothing.
pub struct Workers(Option<Tokio>);

impl Workers {
    pub fn start() -> io::Result<Self> {
        let processors = std::thread::available_parallelism().map_or(2, usize::from);
        let tokio = Builder::new_multi_thread()
            .worker_threads(processors.clamp(2, 4))
            .thread_name("worker")
            .enable_all()
            .build()?;
        Ok(Self(Some(tokio)))
    }

    pub fn handle(&self) -> &Handle {
        // Only `Drop` takes it out.
        match &self.0 {
            Some(tokio) => tokio.handle(),
            None => unreachable!("used after it was dropped"),
        }
    }

    /// For the end of the program, when no window is left: this blocks. Lets servers know that their statements are not
    /// wanted any more, and brings what is being saved to its end, for two seconds at most.
    pub fn finish(mut self, runtime: &Closer) {
        if let Some(tokio) = self.0.take() {
            let closed = tokio.block_on(async { timeout(LAST_WORK, runtime.close()).await });
            if closed.is_err() {
                tracing::warn!("not everything could be ended in time");
            }
            tokio.shutdown_background();
        }
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        // The usual drop waits for threads that wait themselves, such as for a human at the keychain.
        if let Some(tokio) = self.0.take() {
            tokio.shutdown_background();
        }
    }
}
