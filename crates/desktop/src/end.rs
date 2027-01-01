//! How the program ends: nothing that was saved is lost, no server keeps a session, and it does not take long.

use crate::{log::Log, opening::LateCloser};
use std::{
    cell::Cell,
    fs,
    future::pending,
    io, process,
    time::{Duration, Instant},
};
use tandem_runtime::Workers;
use tokio::{
    runtime::Handle,
    signal::unix::{Signal, SignalKind, signal},
    sync::oneshot,
    time::timeout,
};

/// After a signal the process is gone in this time, also if the interface does not react. An ordinary end needs half of
/// it at most, see [`End::reach`].
const PATIENCE: Duration = Duration::from_secs(5);

/// Everything that has to be ended, once.
pub struct End {
    workers: Cell<Option<Workers>>,
    closer: LateCloser,
    log: Log,
}

impl End {
    pub fn new(workers: Workers, closer: LateCloser, log: Log) -> Self {
        Self {
            workers: Cell::new(Some(workers)),
            closer,
            log,
        }
    }

    /// Blocks for 2.5 seconds at most: two for servers, disk and keychain, and half a one for the log. Usually it is a
    /// few milliseconds. A second call does nothing.
    pub fn reach(&self) {
        let Some(workers) = self.workers.take() else {
            return;
        };
        let started = Instant::now();
        // Without a runtime nobody has done anything that could be lost.
        if let Some(closer) = self.closer.get() {
            workers.finish(closer);
        }
        tracing::info!(took = ?started.elapsed(), "end");
        self.log.finish();
    }
}

/// Comes back when the system asks the program to end.
pub fn asked_for(on: &Handle, log: Log) -> impl Future<Output = ()> + use<> {
    let (ask, asked) = oneshot::channel();
    on.spawn(async move {
        let Ok(mut signals) = Signals::new() else {
            // Then a signal ends the process at once, like a crash, and the data withstands that.
            tracing::warn!("signals end this process without asking");
            return;
        };
        signals.next().await;
        tracing::info!("the system asks to end");
        let _ = ask.send(());
        // Whoever asks twice does not want to wait.
        let _ = timeout(PATIENCE, signals.next()).await;
        tracing::error!("ended without waiting for the rest");
        log.finish();
        process::exit(1);
    });
    async move {
        if asked.await.is_err() {
            pending().await
        }
    }
}

struct Signals {
    terminate: Signal,
    interrupt: Signal,
    /// Of a terminal that is closed.
    hangup: Option<Signal>,
}

impl Signals {
    fn new() -> io::Result<Self> {
        let hangup = (!outlives_the_terminal()).then(|| signal(SignalKind::hangup()));
        Ok(Self {
            terminate: signal(SignalKind::terminate())?,
            interrupt: signal(SignalKind::interrupt())?,
            hangup: hangup.transpose()?,
        })
    }

    async fn next(&mut self) {
        let hangup = async {
            match &mut self.hangup {
                Some(hangup) => hangup.recv().await,
                None => pending().await,
            }
        };
        tokio::select! {
            _ = self.terminate.recv() => {}
            _ = self.interrupt.recv() => {}
            _ = hangup => {}
        }
    }
}

/// True if we were started with `nohup`, which a handler of our own would undo. Only Linux tells, and elsewhere we leave
/// things as they are.
fn outlives_the_terminal() -> bool {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let ignored = status.lines().find_map(|line| line.strip_prefix("SigIgn:"));
    let ignored = ignored.and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok());
    // The lowest bit is signal 1, the hangup.
    ignored.is_none_or(|mask| mask & 1 == 1)
}
