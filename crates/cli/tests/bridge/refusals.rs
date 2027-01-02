//! What the port says no to, and how that reaches the agent.

use std::fs;

use serde_json::json;
use tokio::io::AsyncWriteExt;

use crate::support::{App, Client, Folder, TOKEN, call, refusal, reply, request, run};

const NOT_KNOWN: &str = r#"{"jsonrpc":"2.0","error":{"code":-32001,"message":"Tandem does not know this token. It may have been revoked.","data":{"code":"not_allowed","message":"Tandem does not know this token. It may have been revoked.","hint":"Ask the human to connect you again in Tandem.","retry":"no"}}}"#;

#[tokio::test]
async fn a_revoked_agent_hears_what_the_port_says() {
    let folder = Folder::new();
    let app = App::open(&folder, |_, mut client| async move {
        reply(&mut client, 401, "application/json", NOT_KNOWN).await;
    })
    .await;
    let mut client = Client::start(&folder);
    let refusal = refusal(&client.asks(call(1, "tab_read")).await);
    assert_eq!(refusal["code"], "not_allowed");
    assert_eq!(refusal["retry"], "no");
    // Without a handshake the client says that it is not connected, and that is true.
    let greeting = client.greets("2025-11-25").await;
    assert_eq!(greeting["id"], 0);
    assert_eq!(
        greeting["error"]["message"],
        "Tandem does not know this token. It may have been revoked. Ask the human to connect you again in Tandem."
    );
    // Each time that a wrong token is shown, the port counts it. The third one is the end of the handshake.
    app.has_heard(3).await;
}

/// These have no JSON, because the port says them before it has read a message.
#[tokio::test]
async fn a_refusal_in_plain_words_gets_the_id_of_its_request() {
    let folder = Folder::new();
    let _app = App::open(&folder, |heard, mut client| async move {
        let (status, kind, words) = match heard.json()["id"].as_u64().unwrap() {
            1 => (413, "", "The request is larger than 256 KiB."),
            2 => (
                429,
                "",
                "Too many requests of this agent wait for their answers.",
            ),
            3 => (408, "text/plain", "The request took too long to arrive."),
            4 => (403, "", ""),
            5 => (404, "text/html", "<html>another program</html>"),
            7 => (431, "", ""),
            _ => (200, "", "hello"),
        };
        reply(&mut client, status, kind, words).await;
    })
    .await;
    let mut client = Client::start(&folder);
    let mut hears = async |id| {
        let answer = client.asks(call(id, "a")).await;
        assert_eq!(answer["id"], id);
        refusal(&answer)
    };
    let large = hears(1).await;
    assert_eq!(large["message"], "The request is larger than 256 KiB.");
    assert_eq!(large["code"], "not_allowed");
    let many = hears(2).await;
    assert_eq!(many["code"], "rate_limited");
    assert_eq!(many["retry"], "now");
    let slow = hears(3).await;
    assert_eq!(slow["message"], "The request took too long to arrive.");
    let nothing = hears(4).await;
    assert_eq!(nothing["message"], "Tandem answered with status 403.");
    let other = hears(5).await;
    assert_eq!(other["message"], "Tandem answered with status 404.");
    let other = hears(6).await;
    assert_eq!(other["message"], "Tandem answered with status 200.");
    let name = hears(7).await;
    assert_eq!(
        name["message"],
        "The name of what you ask for is too long, or the token of this client is."
    );
    assert_eq!(name["retry"], "no");
}

/// As one answer, and as the event of a stream.
#[tokio::test]
async fn an_answer_that_is_too_large_is_not_called_lost() {
    let folder = Folder::new();
    let _app = App::open(&folder, |heard, mut client| async move {
        let text = "a".repeat(5 * 1024 * 1024);
        let id = &heard.json()["id"];
        let answer = json!({"id": id, "result": {"text": text}});
        match id.as_u64() {
            Some(1) => reply(&mut client, 200, "application/json", &answer.to_string()).await,
            _ => {
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
                let _ = client
                    .write_all(format!("{head}data: {answer}").as_bytes())
                    .await;
            }
        }
    })
    .await;
    let mut client = Client::start(&folder);
    for id in 1..3 {
        let refusal = refusal(&client.asks(call(id, "a")).await);
        assert_eq!(refusal["message"], "The answer is larger than 4 MiB.");
        assert_eq!(refusal["code"], "not_allowed");
    }
}

/// `rmcp` leaves the id out if it could not read the request, but the client waits for an answer with it.
#[tokio::test]
async fn an_error_without_an_id_gets_the_one_of_its_request() {
    let folder = Folder::new();
    let _app = App::open(&folder, |_, mut client| async move {
        let error = r#"{"jsonrpc":"2.0","error":{"code":-32600,"message":"no"}}"#;
        reply(&mut client, 400, "application/json", error).await;
    })
    .await;
    let mut client = Client::start(&folder);
    let answer = client.asks(call("a", "b")).await;
    let error = json!({"code": -32600, "message": "no"});
    assert_eq!(answer, json!({"jsonrpc": "2.0", "id": "a", "error": error}));
}

/// The client looks for the id that it has written. A program that counts with it makes `1.2345678901234568e22` of it.
#[tokio::test]
async fn an_id_comes_back_as_it_was_written() {
    let folder = Folder::new();
    let mut client = Client::start(&folder);
    let ids = ["12345678901234567890123", "1.50", "-0", "\"a\\u00fc\\/\""];
    let mut answers = async |method: &str| {
        for id in ids {
            let asked = format!(r#"{{"jsonrpc":"2.0","id": {id} ,"method":"{method}"}}"#);
            client.types(asked.as_bytes()).await;
            let answer = client.hears_text().await.unwrap();
            assert!(answer.contains(&format!(r#""id":{id},"#)), "{answer}");
        }
    };
    for method in ["initialize", "tools/call", "tools/list"] {
        answers(method).await;
    }
    let _app = App::open(&folder, |_, mut client| async move {
        let error = r#"{"jsonrpc":"2.0","error":{"code":-32600,"message":"no"}}"#;
        reply(&mut client, 400, "application/json", error).await;
    })
    .await;
    answers("tools/list").await;
}

/// The app may have done what it was asked for.
#[tokio::test]
async fn an_answer_that_got_lost_is_not_asked_for_again() {
    let folder = Folder::new();
    let app = App::open(&folder, |heard, mut client| async move {
        if heard.json()["id"] == 2 {
            let half = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 90\r\n\r\n{\"id\"";
            client.write_all(half.as_bytes()).await.unwrap();
        }
    })
    .await;
    let mut client = Client::start(&folder);
    for id in 1..3 {
        let refusal = refusal(&client.asks(call(id, "a")).await);
        assert_eq!(refusal["code"], "source_unavailable");
        assert_eq!(
            refusal["message"],
            "Tandem ended the connection before it answered."
        );
        assert_eq!(app.heard().len(), id);
    }
}

#[tokio::test]
async fn without_a_token_nothing_is_sent() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    for token in [
        None,
        Some(""),
        Some(" "),
        Some("zq-marker\n"),
        Some("zq-marker ü"),
    ] {
        let variables: Vec<_> = token
            .map(|token| ("TANDEM_TOKEN", token))
            .into_iter()
            .collect();
        let mut client = Client::with(&folder, &variables);
        let greeting = client.greets("2025-11-25").await;
        assert_eq!(greeting["error"]["data"]["code"], "not_allowed");
        let refusal = refusal(&client.asks(call(1, "a")).await);
        assert_eq!(refusal["message"], "This client has no token for Tandem.");
        client.stops_speaking();
        client.ends().await;
    }
    assert!(app.heard().is_empty());
}

/// Every user of the machine can read the arguments of a process, and only its own user the environment.
#[tokio::test]
async fn the_token_is_in_no_list_of_processes() {
    let folder = Folder::new();
    let mut client = Client::start(&folder);
    // Before its first answer the system can still show what started it.
    client.asks(request(1, "ping")).await;
    let arguments = fs::read(format!("/proc/{}/cmdline", client.id()));
    if let Ok(arguments) = arguments {
        assert!(arguments.ends_with(b"\0mcp\0"));
    }
    for arguments in [
        &["mcp", TOKEN][..],
        &[TOKEN],
        &["mcp", "--token", TOKEN],
        &[],
    ] {
        let (ended, output, errors) = run(arguments);
        assert_eq!(ended.code(), Some(2));
        assert_eq!(output, "");
        assert!(errors.contains("tandem mcp"), "{errors}");
        assert!(!errors.contains("zq-marker"), "{errors}");
    }
}

#[tokio::test]
async fn a_notification_gets_no_answer_whatever_happens_to_it() {
    let folder = Folder::new();
    let mut client = Client::start(&folder);
    let news = json!({"jsonrpc": "2.0", "method": "notifications/roots/list_changed"});
    client.says(news.clone()).await;
    let app = App::open(&folder, |_, mut client| async move {
        reply(&mut client, 401, "application/json", NOT_KNOWN).await;
    })
    .await;
    client.says(news).await;
    app.has_heard(1).await;
    assert_eq!(client.asks(request(1, "ping")).await["id"], 1);
}
