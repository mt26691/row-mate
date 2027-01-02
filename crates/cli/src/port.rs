//! Calls the app. Each message has a connection of its own, and the port is asked for before each: so it does not matter
//! here if the app closes, moves to another port or starts again between two of them.
//!
//! There is no proxy. The client of `reqwest` would take one from the environment, also for this machine, and it would
//! see the token.

use std::{env, future::pending, net::Ipv4Addr, num::NonZeroU16, os::unix::ffi::OsStringExt};

use http_body_util::Full;
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    client::conn::http1,
    header::{ACCEPT, AUTHORIZATION, CONNECTION, CONTENT_TYPE, HOST, HeaderMap, HeaderValue},
};
use hyper_util::rt::TokioIo;
use tokio::{net::TcpStream, time::timeout};

use crate::{
    message::Message,
    place::{PATIENCE, Place},
    refusal::Refusal,
};

/// How often it goes after a port that is not the same any more, or that lets nobody in.†
const MOVES: usize = 3;

pub struct Port {
    place: Place,
    /// `None` if the configuration of the client has none that could be sent. Printing it does not show it.
    token: Option<HeaderValue>,
}

impl Port {
    pub fn new() -> Self {
        Self {
            place: Place::new(),
            token: env::var_os("TANDEM_TOKEN").and_then(|token| bearer(&token.into_vec())),
        }
    }

    /// Returns when agents can call.
    pub async fn is_open(&self) -> bool {
        self.place.port().await.is_ok()
    }

    /// Sends one message, and `read` gets what comes back. If this is dropped, the connection is closed, and so the app
    /// hears that nobody waits any more.
    pub async fn call<T>(
        &self,
        message: &Message,
        version: Option<HeaderValue>,
        line: Vec<u8>,
        read: impl AsyncFnOnce(Response<Incoming>) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let token = self.token.clone().ok_or(Refusal::NO_TOKEN)?;
        let (port, stream) = self.connect().await?;
        // The system would hold the end of a request back to send more at once.
        let _ = stream.set_nodelay(true);
        let lost = |_| Refusal::LOST;
        let (mut app, connection) = http1::handshake(TokioIo::new(stream)).await.map_err(lost)?;
        let request = request(port, token, message, version, line).ok_or(Refusal::LOST)?;
        tokio::select! {
            answer = async { read(app.send_request(request).await.map_err(lost)?).await } => answer,
            // It can be over before all that came is read.
            () = async { let _ = connection.await; pending().await } => Err(Refusal::LOST),
        }
    }

    /// The port is asked for once more before anything is sent. Tandem says that it has none before it closes one, so if
    /// it says the same again, nobody else can have taken this connection in between.
    async fn connect(&self) -> Result<(NonZeroU16, TcpStream), Refusal> {
        let mut port = self.place.port().await?;
        for _ in 0..MOVES {
            let connect = TcpStream::connect((Ipv4Addr::LOCALHOST, port.get()));
            let stream = timeout(PATIENCE, connect).await;
            let now = self.place.port().await?;
            match stream {
                Ok(Ok(stream)) if now == port => return Ok((port, stream)),
                _ => port = now,
            }
        }
        Err(Refusal::SILENT)
    }
}

/// `None` for what is no token: nothing, or what cannot stand in the head of a request.
fn bearer(token: &[u8]) -> Option<HeaderValue> {
    if token.is_empty() || !token.iter().all(u8::is_ascii_graphic) {
        return None;
    }
    let mut value = HeaderValue::from_bytes(&[b"Bearer ", token].concat()).ok()?;
    value.set_sensitive(true);
    Some(value)
}

fn request(
    port: NonZeroU16,
    token: HeaderValue,
    message: &Message,
    version: Option<HeaderValue>,
    line: Vec<u8>,
) -> Option<Request<Full<Bytes>>> {
    let mut request = Request::post("/mcp").body(Full::from(line)).ok()?;
    let host = HeaderValue::try_from(format!("{}:{port}", Ipv4Addr::LOCALHOST)).ok()?;
    let json = HeaderValue::from_static("application/json");
    let both = HeaderValue::from_static("application/json, text/event-stream");
    let head = request.headers_mut();
    head.insert(HOST, host);
    head.insert(AUTHORIZATION, token);
    head.insert(ACCEPT, both);
    head.insert(CONTENT_TYPE, json);
    head.insert(CONNECTION, HeaderValue::from_static("close"));
    say_what_it_is(head, message, version);
    Some(request)
}

/// The version of the message itself counts more than the one of the handshake. What cannot stand in a head is left out,
/// and then the app says what is missing: it has nothing with such a name.
fn say_what_it_is(head: &mut HeaderMap, message: &Message, version: Option<HeaderValue>) {
    let own = message.version().map(HeaderValue::from_str);
    let version = own.map_or(version, Result::ok);
    let method = HeaderValue::from_str(&message.method).ok();
    let name = message
        .name()
        .and_then(|name| HeaderValue::from_str(name).ok());
    let all = [
        ("mcp-protocol-version", version),
        ("mcp-method", method),
        ("mcp-name", name),
    ];
    for (key, value) in all {
        if let Some(value) = value {
            head.insert(key, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_not_printed() {
        let token = bearer(b"zq-marker").unwrap();
        assert_eq!(token, "Bearer zq-marker");
        assert!(!format!("{token:?}").contains("zq-marker"));
    }
}
