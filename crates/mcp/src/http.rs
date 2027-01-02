//! The port on which agents call.
//!
//! Every program of this machine and every web page in a browser can connect to it, so `door` decides who is let in before
//! `rmcp` sees anything, and `guests` keeps the others from taking up all the room.
//!
//! All of it runs on one thread of its own. `rmcp` reads the JSON of a request without a pause, and has no way to do that
//! elsewhere, so what an agent sends would hold up the commands of the human on the threads that they share.

mod door;
mod guests;
mod strangers;

use std::io;
use std::net::{Ipv4Addr, TcpListener as StdListener};
use std::sync::Arc;
use std::time::Duration;

use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tandem_runtime::AgentView;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::{Builder, Runtime as Tokio};
use tokio::task::{JoinHandle, JoinSet, yield_now};
use tokio::time::{sleep, timeout};

use door::Door;
use guests::{Guest, Guests};

/// How long a client may take to show a token that we know, to send a body, and to read the last answer.†
const PATIENCE: Duration = Duration::from_secs(5);

/// A known client may be silent for so long. `reqwest` gives up a silent connection after 90 s, and should be the first
/// to do so: a request that meets our end on its way is lost.
const SILENCE: Duration = Duration::from_secs(120);

/// For the head of a request.
const MOST_HEAD: usize = 16 * 1024;

/// If the system has no file left for a connection, it has none a moment later either.
const AFTER_A_FAILURE: Duration = Duration::from_millis(100);

/// Listens until it is dropped. Then whatever a client waits for is given up, and its connections are closed.
#[derive(Debug)]
pub struct Server {
    port: u16,
    listening: JoinHandle<()>,
    /// Only `Drop` takes it out.
    thread: Option<Tokio>,
}

/// Why agents cannot connect. The human's work goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum StartError {
    #[error("port {0} is used by another program")]
    PortTaken(u16),
    #[error("the system does not allow port {0}")]
    NotAllowed(u16),
    #[error("port {port} cannot be opened: {why}")]
    Other { port: u16, why: io::ErrorKind },
}

impl Server {
    /// Listens on `127.0.0.1` and nowhere else. `0` takes any free port, for tests. Does not wait, so the window may call
    /// it.
    pub fn start(view: AgentView, port: u16) -> Result<Self, StartError> {
        let error = |error: io::Error| match error.kind() {
            io::ErrorKind::AddrInUse => StartError::PortTaken(port),
            io::ErrorKind::PermissionDenied => StartError::NotAllowed(port),
            why => StartError::Other { port, why },
        };
        let listener = StdListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(error)?;
        listener.set_nonblocking(true).map_err(error)?;
        let port = listener.local_addr().map_err(error)?.port();
        let thread = Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("agents")
            .enable_all()
            .build()
            .map_err(error)?;
        let listener = {
            let _on = thread.enter();
            TcpListener::from_std(listener).map_err(error)?
        };
        let door = Arc::new(Door::new(view, port));
        tracing::info!(port, "agents can connect");
        Ok(Self {
            port,
            listening: thread.spawn(receive(listener, door)),
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Returns when the port is free again.
    pub async fn stop(mut self) {
        self.listening.abort();
        // It says that the task was aborted, and that is what we want.
        let _ = (&mut self.listening).await;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.listening.abort();
        // The usual drop waits, which a task may not.
        if let Some(thread) = self.thread.take() {
            thread.shutdown_background();
        }
    }
}

/// Never ends by itself. The connections are in here, so they end with it.
async fn receive(listener: TcpListener, door: Arc<Door>) {
    let guests = Guests::default();
    let mut connections = JoinSet::new();
    loop {
        let arrived = tokio::select! {
            arrived = listener.accept() => arrived,
            Some(_) = connections.join_next() => continue,
        };
        match arrived {
            Ok((stream, _)) => {
                connections.spawn(receive_one(stream, door.clone(), guests.seat()));
                // Its turn comes before the next connection is taken. So whoever has shown a token already is not sent away
                // by a crowd behind it.
                yield_now().await;
            }
            Err(_) => sleep(AFTER_A_FAILURE).await,
        }
    }
}

async fn receive_one(stream: TcpStream, door: Arc<Door>, guest: Guest) {
    // Answers are small, and the system would hold them back to send more at once.
    let _ = stream.set_nodelay(true);
    let talk = async {
        let service = service_fn(|request| Box::pin(door.answer(request, &guest)));
        let connection = http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(SILENCE)
            .max_buf_size(MOST_HEAD)
            .serve_connection(TokioIo::new(stream), service);
        if let Ok(ended) = connection.without_shutdown().await {
            see_off(ended.io.into_inner()).await;
        }
    };
    tokio::select! {
        () = talk => {}
        () = guest.must_leave() => {}
        () = guest.never_showed_a_token() => {}
    }
}

/// Closes only after the client has stopped sending. If bytes arrive after the end, the system throws away what the client
/// has not read yet, and that is the answer that says what was wrong.
async fn see_off(mut stream: TcpStream) {
    if stream.shutdown().await.is_err() {
        return;
    }
    let mut rest = vec![0; MOST_HEAD];
    let _ = timeout(PATIENCE, async {
        while matches!(stream.read(&mut rest).await, Ok(read) if read > 0) {}
    })
    .await;
}
