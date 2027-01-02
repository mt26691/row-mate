//! A client that sends what is no message, or too much.

use std::future::pending;

use serde_json::json;

use crate::support::{App, Client, Folder, call, refusal, request};

#[tokio::test]
async fn what_is_no_message_is_answered_and_goes_no_further() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let nonsense: [&[u8]; 9] = [
        b"hello",
        b"{\"id\":1,\"method\":\"ping\"",
        b"[{\"id\":1,\"method\":\"ping\"}]",
        b"[1,\"ping\"]",
        b"12",
        b"{}",
        b"{\"id\":1,\"method\":\"\xff\"}",
        b"{\"id\":{},\"method\":\"ping\"}",
        b"{\"id\":1,\"method\":\"ping\"} {\"id\":2,\"method\":\"ping\"}",
    ];
    for line in nonsense {
        client.types(line).await;
        let answer = client.hears().await;
        let code = answer["error"]["code"].as_i64().unwrap();
        assert!([-32700, -32600].contains(&code), "{answer}");
        assert!(answer.get("id").is_none(), "{answer}");
    }
    let answer = client.asks(json!({"id": 4, "method": 5})).await;
    assert_eq!(
        (&answer["id"], &answer["error"]["code"]),
        (&json!(4), &json!(-32600))
    );
    assert!(app.heard().is_empty());

    // Nobody asked for these, and an empty line says nothing.
    client.types(b"").await;
    client.types(b" \r").await;
    client
        .says(json!({"jsonrpc": "2.0", "id": 1, "result": {}}))
        .await;
    client
        .says(json!({"jsonrpc": "2.0", "id": 1, "error": {}}))
        .await;
    assert_eq!(client.asks(request(5, "ping")).await["id"], 5);
    assert_eq!(app.heard().len(), 1);
}

/// What is strange only inside is for the app to judge.
#[tokio::test]
async fn strange_parameters_reach_the_app() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let strange = [
        json!([1, 2]),
        json!(null),
        json!({"name": 5, "_meta": 7}),
        json!({"name": "a\nb: c", "_meta": {"io.modelcontextprotocol/protocolVersion": "ü"}}),
    ];
    for (id, params) in strange.iter().enumerate() {
        let asked = json!({"id": id, "method": "tools/call", "params": params});
        assert_eq!(client.asks(asked).await["id"], id);
    }
    for heard in app.heard() {
        assert!(!heard.names("mcp-name"), "{heard:?}");
        assert!(!heard.names("b"), "{heard:?}");
        assert!(!heard.names("mcp-protocol-version"));
    }
}

#[tokio::test]
async fn a_line_without_an_end_fills_no_memory() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let large = vec![b'a'; 1024 * 1024];
    for _ in 0..64 {
        client.types_on(&large).await;
    }
    client.types(b"").await;
    let answer = client.hears().await;
    assert_eq!(answer["error"]["code"], -32600, "{answer}");
    if let Some(most) = client.most_memory() {
        assert!(most < 40 * 1024 * 1024, "{most} bytes");
    }
    assert!(app.heard().is_empty());
    assert_eq!(client.asks(request(1, "ping")).await["id"], 1);
}

/// The app has a limit of its own and says it. This one is for what nobody should hold in memory.
#[tokio::test]
async fn a_large_request_is_for_the_app_to_refuse() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let mut asked = call(1, "tab_write");
    asked["params"]["arguments"]["text"] = "a".repeat(1024 * 1024).into();
    assert_eq!(client.asks(asked.clone()).await["id"], 1);
    assert_eq!(app.heard()[0].json(), asked);
}

/// As many as one client can have at the port, and some more.
#[tokio::test]
async fn too_many_at_once_are_refused_and_do_not_pile_up() {
    let folder = Folder::new();
    let app = App::open(&folder, |_, client| async move {
        let _stays = client;
        pending().await
    })
    .await;
    let mut client = Client::start(&folder);
    for id in 0..64 {
        client.says(call(id, "result_wait")).await;
    }
    app.has_heard(64).await;
    let answer = client.asks(call(64, "result_wait")).await;
    assert_eq!(answer["id"], 64);
    let refusal = refusal(&answer);
    assert_eq!(refusal["code"], "rate_limited");
    assert_eq!(refusal["retry"], "now");
    assert_eq!(app.heard().len(), 64);
}
