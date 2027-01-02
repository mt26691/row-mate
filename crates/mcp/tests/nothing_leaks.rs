//! No token gets into the log, an error or an answer, and nothing that an agent sends gets into our own log. In a program of
//! its own, because the log belongs to the whole process.
#![cfg(test)]

#[allow(dead_code)]
#[path = "port/support.rs"]
mod support;

use std::io;
use std::sync::{Arc, Mutex};

use support::{Heard, Line, good, open, request, start};
use tandem_core::Secret;
use tandem_mcp::Server;
use tandem_runtime::new_token;
use tokio::runtime::Handle;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::{MakeWriter, layer};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// In place of a statement, a name or anything else that an agent sends.
const MARKER: &str = "zebra-crossing";

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<u8>>>);

impl Seen {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

impl io::Write for Seen {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Seen {
    type Writer = Self;

    fn make_writer(&self) -> Self {
        self.clone()
    }
}

/// Every way in which a token can arrive, right or wrong.
fn requests(port: u16, token: &Secret) -> Vec<String> {
    let good = good(port, token);
    let token = token.expose();
    let (head, body) = good.split_once("\r\n\r\n").unwrap();
    let length = format!("Content-Length: {}", body.len());
    let with_body = |body: &str| {
        let head = head.replace(&length, &format!("Content-Length: {}", body.len()));
        format!("{head}\r\n\r\n{body}")
    };
    let call = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{MARKER}","arguments":{{"sql":"{MARKER}"}}}}}}"#
    );
    let begin = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-11-25","capabilities":{{}},"clientInfo":{{"name":"{MARKER}","version":"1"}}}}}}"#
    );
    let twice = format!("Authorization: Bearer {token}\r\nAuthorization: Bearer {token}\r\n");
    let in_address = format!("POST /mcp?token={token}");
    let basic = format!("Authorization: Basic {token}\r\n");
    let version = "MCP-Protocol-Version: 2026-07-28\r\nMcp-Method: tools/list\r\n";
    let foreign = format!("Origin: https://{MARKER}.example\r\n");
    vec![
        good.clone(),
        with_body(&call),
        with_body(&begin),
        with_body(MARKER),
        good.replace("POST /mcp", "GET /mcp"),
        good.replace("POST /mcp", "POST /other"),
        good.replace("POST /mcp", &in_address),
        good.replace("tools/list", MARKER),
        good.replace("Accept", version)
            .replace("application/json, text", "text"),
        good.replace("Accept", &format!("{foreign}Accept")),
        good.replace("Host: 127.0.0.1", &format!("Host: {MARKER}.example")),
        good.replace(&length, "Content-Length: 99999999"),
        request(port, &twice),
        request(port, &basic),
        request(port, &format!("X-Token: {token}\r\n")),
        // The end comes in the middle of it.
        head.to_owned(),
    ]
}

async fn hears(port: u16, text: &str) -> Option<Heard> {
    let mut line = Line::to(port).await;
    line.say(text).await;
    line.stop_speaking().await;
    line.hear().await
}

#[tokio::test]
async fn no_token_is_said_by_anybody() {
    let (all, ours) = (Seen::default(), Seen::default());
    let of_ours = filter_fn(|about| about.target().starts_with("tandem"));
    let all_layer = layer().with_writer(all.clone()).with_ansi(false);
    let our_layer = layer().with_writer(ours.clone()).with_ansi(false);
    tracing_subscriber::registry()
        .with(all_layer)
        .with(our_layer.with_filter(of_ours))
        .init();

    let (tandem, server, token) = open();
    let (wrong, _) = new_token().unwrap();
    let port = server.port();
    let mut answers = String::new();
    for token in [&token, &wrong] {
        for request in requests(port, token) {
            let heard = hears(port, &request).await;
            answers.push_str(&format!("{heard:?}\n"));
        }
    }
    let taken = Server::start(&Handle::current(), tandem.view(), port).unwrap_err();
    let errors = format!("{taken} {taken:?} {server:?}");
    server.stop().await;
    drop(start(&tandem));

    let all = all.text();
    assert!(all.contains("rmcp"), "it looks at the most detailed log");
    assert!(ours.text().contains("agents can connect"));
    assert!(answers.contains("200"));
    for said in [&all, &answers, &errors] {
        for token in [&token, &wrong] {
            assert!(!said.contains(token.expose()), "a token was said");
        }
    }
    assert!(!ours.text().contains(MARKER), "{}", ours.text());
}
