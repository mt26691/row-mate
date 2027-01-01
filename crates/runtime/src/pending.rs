use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::runtime::Handle;
use tokio::task::JoinHandle;

/// An answer that takes a while. Work on it has begun already, away from the thread that asked.
///
/// Await it in any executor. Dropping it gives the work up, except for a call that blocks: that one comes to its end,
/// and nobody hears of it.
///
/// It always answers, also after a fault of our own and while the program ends, so nobody has to fear that a "please
/// wait" stays for ever.
#[must_use = "dropping it gives the work up"]
pub struct Pending<T> {
    work: JoinHandle<T>,
    /// The answer if the work did not come to one.
    otherwise: fn() -> T,
}

impl<T: Send + 'static> Pending<T> {
    pub(crate) fn start(
        on: &Handle,
        otherwise: fn() -> T,
        work: impl Future<Output = T> + Send + 'static,
    ) -> Self {
        Self {
            work: on.spawn(work),
            otherwise,
        }
    }
}

impl<T> Future for Pending<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        let answer = Pin::new(&mut self.work).poll(context);
        answer.map(|answer| answer.unwrap_or_else(|_| (self.otherwise)()))
    }
}

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        self.work.abort();
    }
}
