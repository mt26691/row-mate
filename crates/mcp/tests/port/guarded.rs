//! Who is let in, and what the others get to know.

use std::time::{Duration, Instant};

use tandem_core::Secret;
use tandem_runtime::new_token;

use crate::support::{Heard, Line, Tandem, ask, good, open, request, start};

fn bearer(token: &Secret) -> String {
    format!("Authorization: Bearer {}\r\n", token.expose())
}

fn nothing_but(heard: &Heard, status: u16) {
    assert_eq!((heard.status, heard.body.as_str()), (status, ""));
    for line in &heard.head {
        assert!(!line.starts_with("access-control"), "{line}");
    }
}

#[tokio::test]
async fn a_known_client_is_let_in_under_both_names_of_this_machine() {
    let (_tandem, server, token) = open();
    let port = server.port();
    for name in ["127.0.0.1", "localhost", "LocalHost"] {
        let request = good(port, &token).replace("127.0.0.1", name);
        let heard = ask(port, &request).await;
        assert_eq!(heard.status, 200, "{name}: {}", heard.body);
    }
}

/// A browser sends the name that the page used, and `Origin` with everything that could do harm.
#[tokio::test]
async fn a_foreign_host_and_any_origin_are_refused_before_the_token_is_looked_at() {
    let (_tandem, server, token) = open();
    let port = server.port();
    let (stranger, _) = new_token().unwrap();
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let with = |lines: &str| (host.clone(), format!("{host}{lines}\r\n"));
    let instead = |lines: String| (host.clone(), lines);
    let foreign = [
        instead(String::new()),
        instead("Host:\r\n".into()),
        instead("Host: 127.0.0.1\r\n".into()),
        instead(format!("Host: 127.0.0.1:{}\r\n", port ^ 1)),
        instead(format!("Host: [::1]:{port}\r\n")),
        instead(format!("Host: 0.0.0.0:{port}\r\n")),
        instead(format!("Host: rebound.example:{port}\r\n")),
        instead(format!("Host: 127.0.0.1.rebound.example:{port}\r\n")),
        instead(format!("Host: 127.0.0.1:{port}@rebound.example\r\n")),
        instead(format!("Host: someone@127.0.0.1:{port}\r\n")),
        with(&format!("Host: rebound.example:{port}")),
        with(&format!("Host: 127.0.0.1:{port}")),
        ("/mcp".into(), format!("http://rebound.example:{port}/mcp")),
        with("Origin:"),
        with("Origin: null"),
        with("Origin: https://page.example"),
        with(&format!("Origin: http://127.0.0.1:{port}")),
        with(&format!("Origin: http://localhost:{port}")),
    ];
    // There are more of these than wrong tokens without a pause, so the last ones would take a second each.
    let before = Instant::now();
    for (from, to) in &foreign {
        let mut answers = vec![];
        for head in [bearer(&token), bearer(&stranger), String::new()] {
            let request = request(port, &head).replacen(from, to, 1);
            answers.push(ask(port, &request).await);
        }
        nothing_but(&answers[0], 403);
        assert!(answers.iter().all(|one| *one == answers[0]), "{answers:?}");
    }
    assert!(before.elapsed() < Duration::from_secs(5));
}

/// Otherwise somebody without a token learns what there is.
#[tokio::test]
async fn whoever_shows_no_token_gets_the_same_answer_to_everything() {
    let (_tandem, server, _) = open();
    let port = server.port();
    let usual = ask(port, &request(port, "")).await;
    nothing_but(&usual, 401);
    assert!(usual.has("www-authenticate: bearer"), "{usual:?}");
    assert!(usual.has("connection: close"), "{usual:?}");

    let changes = [
        ("POST /mcp", "GET /mcp"),
        ("POST /mcp", "DELETE /mcp"),
        ("POST /mcp", "OPTIONS /mcp"),
        ("POST /mcp", "BREW /mcp"),
        ("POST /mcp", "POST /"),
        ("POST /mcp", "POST /.well-known/oauth-protected-resource"),
        ("POST /mcp", "POST *"),
        ("Accept: application/json", "Accept: text/html"),
        ("Content-Type: application/json", "Content-Type: text/plain"),
        ("tools/list", "nothing/we/know"),
        // Nobody waits for what was announced.
        ("Content-Length: ", "Content-Length: 99999999999"),
        (
            "Content-Length: ",
            "Expect: 100-continue\r\nContent-Length: 9",
        ),
        (
            "Accept",
            "Authorization: Basic dXNlcjpwYXNzd29yZA==\r\nAccept",
        ),
        ("Accept", "Authorization: Bearer\r\nAccept"),
        ("Accept", "Authorization: Bearer  \r\nAccept"),
    ];
    for (from, to) in changes {
        let request = request(port, "").replacen(from, to, 1);
        assert_eq!(ask(port, &request).await, usual, "{to}");
    }
}

#[tokio::test]
async fn the_token_counts_only_in_its_place() {
    let (_tandem, server, token) = open();
    let port = server.port();
    let token_ = token.expose();
    for refused in [
        format!("Authorization: {token_}\r\n"),
        format!("Authorization: Basic {token_}\r\n"),
        format!("X-Api-Key: {token_}\r\n"),
        format!("Cookie: token={token_}\r\n"),
        // Which of two is meant, nobody can say.
        bearer(&token) + &bearer(&token),
        bearer(&token) + "Authorization: Bearer x\r\n",
    ] {
        nothing_but(&ask(port, &request(port, &refused)).await, 401);
    }
    let in_the_path = request(port, "").replacen("/mcp", &format!("/mcp?token={token_}"), 1);
    nothing_but(&ask(port, &in_the_path).await, 401);

    // The name of the scheme may be written in any way.
    let other_case = format!("authorization: bearer {token_}\r\n");
    assert_eq!(ask(port, &request(port, &other_case)).await.status, 200);
}

/// The agent can pass this on, and the human can help it.
#[tokio::test]
async fn whoever_shows_an_unknown_token_learns_what_to_do() {
    let (_tandem, server, _) = open();
    let (stranger, _) = new_token().unwrap();
    for token in [stranger, Secret::new("x")] {
        let heard = ask(server.port(), &good(server.port(), &token)).await;
        assert_eq!(heard.status, 401);
        assert!(heard.has("content-type: application/json"), "{heard:?}");
        let body: serde_json::Value = serde_json::from_str(&heard.body).unwrap();
        assert_eq!(body["jsonrpc"], "2.0");
        assert_eq!(body.get("id"), None);
        let error = &body["error"];
        assert_eq!(error["data"]["code"], "not_allowed");
        assert_eq!(error["data"]["message"], error["message"]);
        assert_eq!(error["data"]["retry"], "no");
        assert!(error["data"]["hint"].as_str().unwrap().contains("connect"));
    }
}

#[tokio::test]
async fn a_revoked_token_is_refused_on_a_connection_that_was_open_before() {
    let mut tandem = Tandem::new();
    let (client, token) = tandem.connect_agent();
    let (_, other) = tandem.connect_agent();
    let server = start(&tandem);
    let request = good(server.port(), &token);

    let mut line = Line::to(server.port()).await;
    for _ in 0..3 {
        line.say(&request).await;
        assert_eq!(line.hear().await.unwrap().status, 200);
    }
    tandem.revoke(client);
    line.say(&request).await;
    assert_eq!(line.hear().await.unwrap().status, 401);
    assert!(line.is_closed().await);

    let request = good(server.port(), &other);
    assert_eq!(ask(server.port(), &request).await.status, 200);
}

/// It may well be a token that Tandem knows, so the agent is not sent to the human for a new one.
#[tokio::test]
async fn while_nobody_knows_the_clients_no_token_is_called_wrong() {
    let tandem = Tandem::new();
    let server = start(&tandem);
    let (token, _) = new_token().unwrap();
    let before = Instant::now();
    for _ in 0..15 {
        let heard = ask(server.port(), &good(server.port(), &token)).await;
        assert_eq!(heard.status, 503);
        let body: serde_json::Value = serde_json::from_str(&heard.body).unwrap();
        assert_eq!(body["error"]["data"]["code"], "source_unavailable");
    }
    assert!(before.elapsed() < Duration::from_secs(4), "one second each");
}
