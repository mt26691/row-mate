//! What goes through, in both directions.

use std::time::Duration;

use serde_json::json;
use tokio::{io::AsyncWriteExt, time::sleep};

use crate::support::{App, Client, Folder, TOKEN, call, reply, request};

const META: &str = "io.modelcontextprotocol/protocolVersion";

#[tokio::test]
async fn a_request_goes_to_the_app_as_it_is_and_the_answer_comes_back_as_it_is() {
    let folder = Folder::new();
    let answer = r#"{"jsonrpc":"2.0", "id":7, "new":1.50, "result":{"a":"ü\n"}}"#;
    let app = App::open(&folder, move |_, mut client| async move {
        reply(&mut client, 200, "application/json", answer).await;
    })
    .await;
    let mut client = Client::start(&folder);
    let asked = r#"{"id" : 7,"unknown":1.50,"jsonrpc":"2.0","method":"tools/list"}"#;
    client.types(asked.as_bytes()).await;
    assert_eq!(client.hears_text().await.as_deref(), Some(answer));

    let heard = &app.heard()[0];
    assert_eq!(heard.body, asked);
    assert!(heard.has(&format!("host: 127.0.0.1:{}", app.port())));
    assert!(heard.has(&format!("authorization: Bearer {TOKEN}")));
    assert!(heard.has("accept: application/json, text/event-stream"));
    assert!(heard.has("content-type: application/json"));
    assert!(!heard.names("origin"));
    client.stops_speaking();
    assert!(client.ends().await.success());
}

/// Each request says by itself what it speaks, and the address has to say the same.
#[tokio::test]
async fn the_version_without_a_handshake_has_its_headers() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let mut asked = call("one", "tab_read");
    asked["params"]["_meta"] = json!({ META: "2026-07-28" });
    assert_eq!(client.asks(asked).await["id"], "one");

    let heard = &app.heard()[0];
    assert!(heard.has("mcp-protocol-version: 2026-07-28"));
    assert!(heard.has("mcp-method: tools/call"));
    assert!(heard.has("mcp-name: tab_read"));
}

/// The client says the version once, and the app has nowhere to keep it.
#[tokio::test]
async fn the_version_of_the_handshake_goes_with_every_later_request() {
    let folder = Folder::new();
    let app = App::open(&folder, |heard, mut client| async move {
        let id = &heard.json()["id"];
        let result = json!({"protocolVersion": "2025-06-18"});
        let answer = json!({"jsonrpc": "2.0", "id": id, "result": result});
        reply(&mut client, 200, "application/json", &answer.to_string()).await;
    })
    .await;
    let mut client = Client::start(&folder);
    let greeting = client.greets("2025-11-25").await;
    assert_eq!(greeting["result"], json!({"protocolVersion": "2025-06-18"}));
    client.asks(request(1, "tools/list")).await;

    let heard = app.heard();
    assert!(!heard[0].names("mcp-protocol-version"));
    let last = heard.last().unwrap();
    assert!(last.has("mcp-protocol-version: 2025-06-18"));

    // It can begin again, with another version than the one from before.
    client.greets("2024-11-05").await;
    let heard = app.heard();
    let again = heard.iter().rfind(|one| one.json()["id"] == 0).unwrap();
    assert!(!again.names("mcp-protocol-version"));
}

#[tokio::test]
async fn what_a_tool_says_before_its_answer_comes_at_once() {
    let folder = Folder::new();
    let app = App::open(&folder, |_, mut client| async move {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
        let first = "id: 0\r\ndata:\r\n\r\n: still here\n\ndata: {\"method\":\ndata: \"notifications/progress\"}\n\n";
        client.write_all([head, first].concat().as_bytes()).await.unwrap();
        // The client hears the first one while the second one is not there yet.
        let mut next = [0];
        let _ = tokio::io::AsyncReadExt::read(&mut client, &mut next).await;
    })
    .await;
    let mut client = Client::start(&folder);
    client.says(call(5, "result_wait")).await;
    assert_eq!(client.hears().await["method"], "notifications/progress");
    app.ends().await;

    let _app = App::open(&folder, |_, mut client| async move {
        let text = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n\r\nevent: message\ndata: {\"id\":6,\"re";
        client.write_all(text.as_bytes()).await.unwrap();
        sleep(Duration::from_millis(50)).await;
        client.write_all(b"sult\":{}}\n\n").await.unwrap();
    })
    .await;
    // The first call has lost its answer with the app that it asked.
    assert_eq!(client.hears().await["id"], 5);
    let answer = client.asks(call(6, "result_wait")).await;
    assert_eq!(answer, json!({"id": 6, "result": {}}));
}

#[tokio::test]
async fn a_slow_call_holds_up_nobody() {
    let folder = Folder::new();
    let app = App::open(&folder, |heard, mut client| async move {
        let id = &heard.json()["id"];
        if *id == 1 {
            sleep(Duration::from_secs(600)).await;
        }
        let answer = json!({"id": id, "result": {}}).to_string();
        reply(&mut client, 200, "application/json", &answer).await;
    })
    .await;
    let mut client = Client::start(&folder);
    client.says(call(1, "result_wait")).await;
    app.has_heard(1).await;
    assert_eq!(client.asks(call(2, "tab_read")).await["id"], 2);
}

/// The environment of a client often names a proxy, and that one must not get the token.
#[tokio::test]
async fn no_proxy_is_asked() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let nobody = "http://127.0.0.1:9";
    let mut variables = vec![("TANDEM_TOKEN", TOKEN)];
    variables
        .extend(["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"].map(|name| (name, nobody)));
    let mut client = Client::with(&folder, &variables);
    client.asks(request(1, "tools/list")).await;
    assert_eq!(app.heard().len(), 1);
}
