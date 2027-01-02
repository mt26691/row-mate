//! What is checked before a request reaches the tools, in this order: where it comes from, whose token it has, and its size.

use std::convert::Infallible;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{
    AUTHORIZATION, CONNECTION, CONTENT_TYPE, HOST, HeaderMap, HeaderValue, ORIGIN, WWW_AUTHENTICATE,
};
use hyper::http::request::Parts;
use hyper::{Request, Response, StatusCode};
use rmcp::model::{ErrorCode, ErrorData, JsonRpcError};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use tandem_core::{ClientId, Code, Secret};
use tandem_runtime::{AgentError, AgentView};
use tokio::time::{Instant, sleep, timeout};

use super::PATIENCE;
use super::guests::Guest;
use super::strangers::WrongTokens;
use crate::tools::Tools;

const PATH: &str = "/mcp";

/// Names and numbers, and later a statement. Nothing is larger before S4, where an agent writes a text into a tab.† JSON
/// that is made for it takes 70 times as much memory as it is long.
const MOST_BODY: usize = 256 * 1024;

/// How long a wrong token waits for its answer after there were too many.†
const HELD_BACK: Duration = Duration::from_secs(1);

/// From the range that JSON-RPC leaves to servers, and not used by MCP.
const REFUSED: ErrorCode = ErrorCode(-32001);

type Reply = Response<BoxBody<Bytes, Infallible>>;

pub(super) struct Door {
    view: AgentView,
    /// How this server is called on this machine. A web page that made its own name point to us sends that name.
    names: [String; 2],
    wrong: Mutex<WrongTokens>,
    mcp: StreamableHttpService<Tools, NeverSessionManager>,
}

/// Why somebody is not let in.
enum Refusal {
    /// From a web page, or through a name that is not ours.
    Foreign,
    NoToken,
    /// What the view says to this token.
    Token(AgentError),
}

impl Door {
    pub(super) fn new(view: AgentView, port: u16) -> Self {
        // Without sessions, older clients are served like new ones. One JSON object is the whole answer then.
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(MOST_BODY)
            .enforce_origin_validation();
        Self {
            view,
            names: ["127.0.0.1", "localhost"].map(|name| format!("{name}:{port}")),
            wrong: Mutex::default(),
            mcp: StreamableHttpService::new(|| Ok(Tools), Arc::default(), config),
        }
    }

    pub(super) async fn answer(
        &self,
        request: Request<Incoming>,
        guest: &Guest,
    ) -> Result<Reply, Infallible> {
        let (head, body) = request.into_parts();
        let client = match self.admit(&head) {
            Ok(client) => client,
            Err(refusal) => {
                guest.is_a_stranger();
                if self.has_to_wait(&refusal) {
                    sleep(HELD_BACK).await;
                }
                return Ok(refusal.reply());
            }
        };
        if !guest.is(client) {
            let words = "Too many requests of this agent wait for their answers.";
            return Ok(last(plain(StatusCode::TOO_MANY_REQUESTS, words)));
        }
        let reply = self.serve(client, head, body, guest).await;
        guest.is_answered(client);
        Ok(reply)
    }

    /// Reads only the head, and says the same about every path, method and length.
    fn admit(&self, head: &Parts) -> Result<ClientId, Refusal> {
        if !self.is_for_us(head) || head.headers.contains_key(ORIGIN) {
            return Err(Refusal::Foreign);
        }
        let token = token(&head.headers).ok_or(Refusal::NoToken)?;
        self.view.identify(&token).map_err(Refusal::Token)
    }

    fn is_for_us(&self, head: &Parts) -> bool {
        let ours = |name: &str| {
            self.names
                .iter()
                .any(|ours| ours.eq_ignore_ascii_case(name))
        };
        // A request can also name the host in its first line, and then that one counts.
        let first = head.uri.authority();
        let host = only(&head.headers, HOST).and_then(|host| host.to_str().ok());
        host.is_some_and(ours) && first.is_none_or(|first| ours(first.as_str()))
    }

    /// The minute has to pass for wrong tokens only. Whoever has a token that we know never comes here.
    fn has_to_wait(&self, refusal: &Refusal) -> bool {
        let Refusal::Token(AgentError {
            code: Code::NotAllowed,
            ..
        }) = refusal
        else {
            return false;
        };
        let mut wrong = self.wrong.lock().unwrap_or_else(PoisonError::into_inner);
        wrong.one_more(Instant::now())
    }

    async fn serve(&self, client: ClientId, head: Parts, body: Incoming, guest: &Guest) -> Reply {
        if head.uri.path() != PATH {
            return plain(StatusCode::NOT_FOUND, "Tandem answers at /mcp only.");
        }
        let body = Limited::new(body, MOST_BODY).collect();
        let body = match timeout(PATIENCE, body).await {
            Ok(Ok(body)) => body.to_bytes(),
            Ok(Err(why)) if why.is::<LengthLimitError>() => {
                let words = "The request is larger than 256 KiB.";
                return last(plain(StatusCode::PAYLOAD_TOO_LARGE, words));
            }
            Ok(Err(_)) => {
                let words = "The request ended too early.";
                return last(plain(StatusCode::BAD_REQUEST, words));
            }
            Err(_) => {
                let words = "The request took too long to arrive.";
                return last(plain(StatusCode::REQUEST_TIMEOUT, words));
            }
        };
        guest.waits(client);
        let head = for_the_tools(head, client);
        self.mcp
            .handle(Request::from_parts(head, Full::new(body)))
            .await
    }
}

/// `rmcp` hands the whole head on, and a tool that logs or returns it would say the token. Who called is all they need.
fn for_the_tools(mut head: Parts, client: ClientId) -> Parts {
    head.headers.remove(AUTHORIZATION);
    head.extensions.insert(client);
    head
}

impl Refusal {
    fn reply(self) -> Reply {
        last(match self {
            Self::Foreign => plain(StatusCode::FORBIDDEN, ""),
            Self::NoToken => unauthorized(plain(StatusCode::UNAUTHORIZED, "")),
            Self::Token(error) if error.code == Code::NotAllowed => {
                unauthorized(explained(StatusCode::UNAUTHORIZED, &error))
            }
            Self::Token(error) => explained(StatusCode::SERVICE_UNAVAILABLE, &error),
        })
    }
}

/// `None` also if there are two, because nobody can say which one is meant.
fn only(headers: &HeaderMap, name: hyper::header::HeaderName) -> Option<&HeaderValue> {
    let mut all = headers.get_all(name).iter();
    all.next().filter(|_| all.next().is_none())
}

fn token(headers: &HeaderMap) -> Option<Secret> {
    let (scheme, token) = only(headers, AUTHORIZATION)?
        .to_str()
        .ok()?
        .split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then(|| Secret::new(token))
}

fn plain(status: StatusCode, words: &'static str) -> Reply {
    let mut reply = Response::new(Full::new(Bytes::from_static(words.as_bytes())).boxed());
    *reply.status_mut() = status;
    reply
}

/// The form in which `rmcp` answers a request whose id it has not read.
fn explained(status: StatusCode, error: &AgentError) -> Reply {
    let data = serde_json::to_value(error).ok();
    let message = error.message.as_str().to_owned();
    let error = JsonRpcError::new(None, ErrorData::new(REFUSED, message, data));
    let mut reply = plain(status, "");
    if let Ok(body) = serde_json::to_vec(&error) {
        *reply.body_mut() = Full::from(body).boxed();
        let json = HeaderValue::from_static("application/json");
        reply.headers_mut().insert(CONTENT_TYPE, json);
    }
    reply
}

fn unauthorized(mut reply: Reply) -> Reply {
    let bearer = HeaderValue::from_static("Bearer");
    reply.headers_mut().insert(WWW_AUTHENTICATE, bearer);
    reply
}

fn last(mut reply: Reply) -> Reply {
    let close = HeaderValue::from_static("close");
    reply.headers_mut().insert(CONNECTION, close);
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_learn_who_calls_and_not_with_which_token() {
        let (head, ()) = Request::post(PATH)
            .header(HOST, "127.0.0.1")
            .header(AUTHORIZATION, "Bearer abc")
            .body(())
            .unwrap()
            .into_parts();
        let head = for_the_tools(head, ClientId::new(3));
        assert_eq!(head.extensions.get(), Some(&ClientId::new(3)));
        assert!(head.headers.contains_key(HOST));
        assert!(!format!("{head:?}").contains("abc"));
    }
}
