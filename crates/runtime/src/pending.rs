use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::runtime::Handle;
use tokio::task::JoinHandle;

/// An answer that takes a while. Work on it has begun already, away from the thread that asked.
///
/// Await it in any executor. Dropping it gives the work up, except for a call that blocks: that one comes to its end,
/// and nobody hears of it.
#[must_use = "dropping it gives the work up"]
pub struct Pending<T>(JoinHandle<T>);

impl<T: Send + 'static> Pending<T> {
    pub(crate) fn start(on: &Handle, work: impl Future<Output = T> + Send + 'static) -> Self {
        Self(on.spawn(work))
    }
}

impl<T> Future for Pending<T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        match Pin::new(&mut self.0).poll(context) {
            Poll::Ready(Ok(answer)) => Poll::Ready(answer),
            // The program is ending, or the work has a fault of its own, which the log names. Either way there is no
            // answer, and one that we make up would be worse.
            Poll::Ready(Err(_)) | Poll::Pending => Poll::Pending,
        }
    }
}

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}
