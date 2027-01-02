//! The way to a server: its address, and the connection with or without TLS.

use std::convert::Infallible;
use std::io::{self, ErrorKind};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use socket2::{SockRef, TcpKeepalive};
use tandem_connector_api::{ConnectCause, ConnectError, PostgresConfig, TlsMode, TlsReport};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpStream, UnixStream, lookup_host};
use tokio::time::timeout;
use tokio_postgres::tls::{ChannelBinding, TlsConnect, TlsStream};

use super::doorman::Doorman;
use super::listener::Listener;
use super::tls::{Encrypted, Tls};
use super::{Deadline, failure, other};

/// PostgreSQL's own question whether the server speaks TLS: a length, and a number where the protocol version would be.
const TLS_REQUEST: [u8; 8] = [0, 0, 0, 8, 4, 210, 22, 47];

/// A dead connection is noticed after about a minute, for example when a VPN dropped while a query runs. Without this
/// the system asks for the first time after two hours.
const KEEPALIVE: TcpKeepalive = TcpKeepalive::new()
    .with_time(Duration::from_secs(30))
    .with_interval(Duration::from_secs(10))
    .with_retries(3);

/// Keepalive only asks while nothing is on its way. What was sent into a dead network is sent again for up to a quarter
/// of an hour, and this ends it. It counts only what nobody has taken, so a long query is safe. With both set, this also
/// decides how long keepalive tries, and so it is the same minute.
#[cfg(target_os = "linux")]
const UNTAKEN: Duration = Duration::from_secs(60);

/// Where one server is, and what its TLS has to fulfil.
///
/// A session keeps it, because a cancel needs a second connection to the very same server, as well protected as the
/// first. The name is not looked up again: by then it can lead somewhere else.
#[derive(Clone)]
pub(crate) struct Way {
    address: Address,
    tls: Option<Arc<Tls>>,
}

#[derive(Clone)]
pub(super) enum Address {
    Tcp(SocketAddr),
    Socket(PathBuf),
}

impl Way {
    /// Finds the server and opens the first connection to it.
    pub async fn find(to: &PostgresConfig, by: Deadline) -> Result<(Self, Line), ConnectError> {
        let addresses = Address::of(to, by).await?;
        let (address, stream) = reach(addresses, by).await?;
        // Only now, so that a fault in the certificate file also says that host and port are right.
        let tls = match to.tls {
            TlsMode::Off => None,
            _ => {
                let authorities = by.keep("The trusted authorities could not be read", Tls::of(to));
                Some(Arc::new(authorities.await?))
            }
        };
        let way = Self { address, tls };
        let line = way.protect(stream, by).await?;
        Ok((way, line))
    }

    /// Another connection to the same server.
    pub async fn again(&self, by: Deadline) -> Result<Line, ConnectError> {
        let (_, stream) = reach(vec![self.address.clone()], by).await?;
        self.protect(stream, by).await
    }

    /// Whether a password may go to this server as it is.
    pub fn carries_clear_text(&self) -> bool {
        self.tls.as_ref().is_some_and(|tls| tls.proves_the_server())
    }

    async fn protect(&self, stream: Stream, by: Deadline) -> Result<Line, ConnectError> {
        let Some(tls) = &self.tls else {
            return Ok(Line::new(stream, None));
        };
        let Stream::Tcp(stream) = stream else {
            return Err(no_tls_on_a_socket());
        };
        let agreed = async {
            let (stream, report) = tls.shake_hands(ask_for_tls(stream).await?).await?;
            Ok(Line::new(Stream::Tls(Box::new(stream)), Some(report)))
        };
        by.keep("The server did not agree on TLS", agreed).await
    }
}

impl Address {
    async fn of(to: &PostgresConfig, by: Deadline) -> Result<Vec<Self>, ConnectError> {
        let unknown = |why: &str| failure(ConnectCause::UnknownHost, why);
        if to.host.is_empty() {
            return Err(unknown("The source names no host."));
        }
        if to.host.starts_with('/') {
            if to.tls != TlsMode::Off {
                return Err(no_tls_on_a_socket());
            }
            let file = format!(".s.PGSQL.{}", to.port);
            return Ok(vec![Self::Socket(PathBuf::from(&to.host).join(file))]);
        }
        let look_up = async {
            // The system tells us no reason that a program can read, so a missing network counts as unknown too.
            let found = lookup_host((to.host.as_str(), to.port))
                .await
                .map_err(|error| unknown(&error.to_string()))?;
            let found: Vec<_> = found.map(Self::Tcp).collect();
            if found.is_empty() {
                return Err(unknown("The name has no address."));
            }
            Ok(found)
        };
        // Not `UnknownHost`: without an answer nobody knows whether the name exists.
        by.keep("The name of the host could not be looked up", look_up)
            .await
    }

    async fn connect(&self) -> io::Result<Stream> {
        match self {
            Self::Tcp(address) => {
                let stream = TcpStream::connect(address).await?;
                stream.set_nodelay(true)?;
                let socket = SockRef::from(&stream);
                socket.set_tcp_keepalive(&KEEPALIVE)?;
                // macOS has an option of its own for this, which neither `socket2` nor `libc` know. Setting it would
                // take `unsafe`.
                #[cfg(target_os = "linux")]
                socket.set_tcp_user_timeout(Some(UNTAKEN))?;
                Ok(Stream::Tcp(stream))
            }
            Self::Socket(path) => UnixStream::connect(path).await.map(Stream::Socket),
        }
    }

    fn failure(&self, error: &io::Error) -> ConnectError {
        let cause = match (self, error.kind()) {
            (_, ErrorKind::ConnectionRefused) => ConnectCause::ClosedPort,
            // The name of the socket holds the port, and its folder is what the source calls host.
            (Self::Socket(path), ErrorKind::NotFound) => match path.parent() {
                Some(folder) if folder.is_dir() => ConnectCause::ClosedPort,
                _ => ConnectCause::UnknownHost,
            },
            _ => ConnectCause::Other,
        };
        failure(cause, error.to_string())
    }
}

/// Tries one address after the other until one answers. Each gets an equal share of the time that is left. Otherwise
/// the first could use up the time of all others, as IPv6 does in networks that drop it.
pub(super) async fn reach(
    addresses: Vec<Address>,
    by: Deadline,
) -> Result<(Address, Stream), ConnectError> {
    let mut failed = other("The server has no address.");
    let count = addresses.len();
    for (tried, address) in addresses.into_iter().enumerate() {
        let waiting = u32::try_from(count - tried).unwrap_or(u32::MAX);
        let error = match timeout(by.left() / waiting, address.connect()).await {
            Ok(Ok(stream)) => return Ok((address, stream)),
            Ok(Err(error)) => address.failure(&error),
            Err(_) => other(
                "The server does not answer. A firewall may drop what we send, or a VPN is not connected.",
            ),
        };
        // A refusal says the most: the host is there, and only nobody listens on this port.
        if failed.cause != ConnectCause::ClosedPort {
            failed = error;
        }
    }
    Err(failed)
}

/// Reads exactly the one byte of the answer. Whatever somebody in the middle sent behind it stays in the connection,
/// where TLS reads it and fails. It can never pass for something that came through TLS.
async fn ask_for_tls(mut stream: TcpStream) -> Result<TcpStream, ConnectError> {
    let answer = async {
        stream.write_all(&TLS_REQUEST).await?;
        stream.read_u8().await
    };
    match answer.await {
        Ok(b'S') => Ok(stream),
        Ok(b'N') => Err(other(
            "The server offers no TLS, and the source demands it. Nothing else was sent.",
        )),
        // `E` too: a server that is out of processes sends a text behind it. Anybody could have sent that text, so it is
        // not shown.
        Ok(_) => Err(not_postgres()),
        Err(error) => Err(broken(&error)),
    }
}

/// libpq drops TLS here without a word. Whoever asked for it should know that there is none.
fn no_tls_on_a_socket() -> ConnectError {
    other("A local socket has no TLS. Switch TLS off for this source.")
}

pub(super) fn not_postgres() -> ConnectError {
    other("Something answers on this port, but not as PostgreSQL does.")
}

pub(super) fn hung_up() -> ConnectError {
    other(
        "The server closed the connection in the middle of the login. A tunnel, a proxy or a firewall does that when \
         it cannot reach the server itself.",
    )
}

pub(super) fn broken(error: &io::Error) -> ConnectError {
    match error.kind() {
        ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe => hung_up(),
        _ => other(error.to_string()),
    }
}

pub(super) enum Stream {
    Tcp(TcpStream),
    Socket(UnixStream),
    Tls(Box<Encrypted>),
}

trait ReadWrite: AsyncRead + AsyncWrite + Unpin {}
impl<T: AsyncRead + AsyncWrite + Unpin> ReadWrite for T {}

/// One connection, protected as the source demands. The driver gets it ready made, see [`Ready`].
pub(crate) struct Line {
    stream: Stream,
    pub tls: Option<TlsReport>,
    /// A cancel has no login, and nothing is heard in it.
    pub(super) watched: Option<(Doorman, Listener)>,
}

impl Line {
    fn new(stream: Stream, tls: Option<TlsReport>) -> Self {
        Self {
            stream,
            tls,
            watched: None,
        }
    }

    fn stream(&mut self) -> Pin<&mut dyn ReadWrite> {
        let stream: &mut dyn ReadWrite = match &mut self.stream {
            Stream::Tcp(stream) => stream,
            Stream::Socket(stream) => stream,
            Stream::Tls(stream) => stream,
        };
        Pin::new(stream)
    }

    /// Waits until the server has closed the connection.
    pub async fn closed(&mut self) {
        let mut rest = [0; 64];
        while self.read(&mut rest).await.is_ok_and(|read| read > 0) {}
    }
}

impl AsyncRead for Line {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        loop {
            ready!(self.stream().poll_read(context, buffer))?;
            let read = buffer.filled().len();
            let Some((doorman, listener)) = &mut self.watched else {
                return Poll::Ready(Ok(()));
            };
            // If he says no, the driver gets this error and never sees what was read.
            let after = doorman
                .look(&mut buffer.filled_mut()[before..])
                .map_err(io::Error::other)?;
            let left_out = after.len() - listener.listen(after);
            buffer.set_filled(read - left_out);
            // To read nothing means that the connection has ended. So if all of it was left out, this reads on.
            if read == before || read - left_out > before {
                return Poll::Ready(Ok(()));
            }
        }
    }
}

impl AsyncWrite for Line {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.stream().poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream().poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream().poll_shutdown(context)
    }
}

impl TlsStream for Line {
    fn channel_binding(&self) -> ChannelBinding {
        match &self.stream {
            Stream::Tls(stream) => stream.channel_binding(),
            Stream::Tcp(_) | Stream::Socket(_) => ChannelBinding::none(),
        }
    }
}

/// So that a cancel can lend its connection to the driver and then wait for its end.
impl TlsStream for &mut Line {
    fn channel_binding(&self) -> ChannelBinding {
        Line::channel_binding(self)
    }
}

/// Stands where the driver would do TLS itself. There we would not learn which version was agreed on, and a server
/// without TLS could only be told from other faults by the text of the driver.
pub(crate) struct Ready;

impl<S: TlsStream + Unpin> TlsConnect<S> for Ready {
    type Stream = S;
    type Error = Infallible;
    type Future = std::future::Ready<Result<S, Infallible>>;

    fn connect(self, line: S) -> Self::Future {
        std::future::ready(Ok(line))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use tokio::net::TcpListener;

    use super::*;

    /// That this ends a session was tried by hand, because it takes a network that goes away.
    #[tokio::test]
    async fn what_nobody_takes_is_given_up() {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = Address::Tcp(server.local_addr().unwrap());
        let Stream::Tcp(stream) = address.connect().await.unwrap() else {
            panic!("another kind of connection");
        };
        let untaken = SockRef::from(&stream).tcp_user_timeout().unwrap();
        assert_eq!(untaken, Some(UNTAKEN));
    }
}
