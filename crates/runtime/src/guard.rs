//! Code of a connector or of the store can panic. Here it stops, and what the panic says is not printed: it can hold a
//! piece of a statement or a value, as the message of a string that is cut in the middle of a character does.

use std::cell::Cell;
use std::future::Future;
use std::panic::{self, AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::Once;
use std::task::{Context, Poll, ready};
use std::thread;

use tokio::task::spawn_blocking;

thread_local! {
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

/// Something panicked. Only the log knows where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Broke;

/// For a call that does not wait.
pub(crate) fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, Broke> {
    hide_messages();
    let outside = INSIDE.replace(true);
    // What a connector leaves behind is not used again: a session is dropped after a panic.
    let end = catch_unwind(AssertUnwindSafe(work));
    INSIDE.set(outside);
    end.map_err(|_| Broke)
}

/// For a call that keeps its thread for a while, because it computes, or waits for the disk or for a human.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Broke> {
    // The other error is the end of tokio.
    spawn_blocking(|| guarded(work)).await.unwrap_or(Err(Broke))
}

/// For a call that waits.
pub(crate) fn guard<F: Future>(work: F) -> Guard<F> {
    Guard(Some(Box::pin(work)))
}

pub(crate) struct Guard<F>(Option<Pin<Box<F>>>);

impl<F: Future> Future for Guard<F> {
    type Output = Result<F::Output, Broke>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let Some(work) = &mut self.0 else {
            return Poll::Pending;
        };
        let end = match guarded(|| work.as_mut().poll(context)) {
            Ok(poll) => Ok(ready!(poll)),
            Err(broke) => Err(broke),
        };
        Poll::Ready(end)
    }
}

impl<F> Drop for Guard<F> {
    fn drop(&mut self) {
        let work = self.0.take();
        let _ = guarded(|| drop(work));
    }
}

/// Panics anywhere else are reported as before.
fn hide_messages() {
    static ONCE: Once = Once::new();
    // Then the hook cannot be changed, and trying to would end the process.
    if thread::panicking() {
        return;
    }
    ONCE.call_once(|| {
        let usual = panic::take_hook();
        panic::set_hook(Box::new(move |panic| {
            if !INSIDE.get() {
                return usual(panic);
            }
            match panic.location() {
                Some(at) => {
                    tracing::error!(file = at.file(), line = at.line(), "a panic was stopped")
                }
                None => tracing::error!("a panic was stopped"),
            }
        }));
    });
}
