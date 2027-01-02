//! A client that sends what is no message, or too much.

use std::{
    future::pending,
    time::{Duration, Instant},
};

use serde_json::json;

use crate::support::{App, Client, Folder, call, refusal, request};

#[tokio::test]
async fn what_is_no_message_is_answered_and_goes_no_further() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let nonsense: [&[u8]; 11] = [
        b"hello",
        b"{\"id\":1,\"method\":\"ping\"",
        b"[{\"id\":1,\"method\":\"ping\"}]",
        b"[1,\"ping\"]",
        b"12",
        b"{}",
        b"{\"id\":1,\"method\":\"\xff\"}",
        b"{\"id\":{},\"method\":\"ping\"}",
        b"{\"id\":true,\"method\":\"ping\"}",
        // The port says the same. Without an answer, the client would wait.
        b"{\"id\":null,\"method\":\"ping\"}",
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

/// The app takes 256 KiB. What is larger would only fill the memory until it has said so.
#[tokio::test]
async fn a_request_that_the_app_would_not_take_is_refused_here() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let of = |id: u32, size: usize| {
        let mut asked = call(id, "tab_write");
        let rest = size - asked.to_string().len();
        asked["params"]["arguments"]["a"] = "a".repeat(rest - r#""a":"""#.len()).into();
        assert_eq!(asked.to_string().len(), size);
        asked
    };
    let most = of(1, 256 * 1024);
    assert_eq!(client.asks(most.clone()).await["id"], 1);
    assert_eq!(app.heard()[0].json(), most);
    client.says(of(2, 256 * 1024 + 1)).await;
    for id in 3..15 {
        client.says(of(id, 4 * 1024 * 1024)).await;
    }
    for id in 2..15 {
        let answer = client.hears().await;
        assert_eq!(answer["id"], id);
        let refusal = refusal(&answer);
        assert_eq!(refusal["message"], "The request is larger than 256 KiB.");
        assert_eq!(refusal["retry"], "no");
    }
    assert_eq!(app.heard().len(), 1);
    if let Some(most) = client.most_memory() {
        assert!(most < 40 * 1024 * 1024, "{most} bytes");
    }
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
    // It asks whether somebody is there, and a client may end everything if nobody says so.
    let answer = client.asks(request(65, "ping")).await;
    assert_eq!(answer, json!({"jsonrpc": "2.0", "id": 65, "result": {}}));
    assert_eq!(app.heard().len(), 64);
}

/// Its output is full, and nothing that it says gets out any more.
#[tokio::test]
async fn a_client_that_does_not_read_can_still_cancel_and_end() {
    let folder = Folder::new();
    let (app, gone) = crate::closing::that_waits(&folder).await;
    let mut client = Client::start(&folder);
    client.says(call("long", "result_wait")).await;
    app.has_heard(1).await;
    let large = vec![b'a'; 4 * 1024 * 1024 + 1];
    for _ in 0..3000 {
        client.types(b"nonsense").await;
    }
    client.types(&large).await;
    for id in 0..100 {
        client.says(call(id, "result_wait")).await;
    }
    client
        .says(json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": "long"}}))
        .await;
    crate::support::soon(gone.notified()).await;
    let since = Instant::now();
    client.stops_speaking();
    client.ends().await;
    // It gives itself one second. Here the machine may be busy.
    assert!(since.elapsed() < Duration::from_secs(10));
}

/// It writes a lot at once and reads after that.
#[tokio::test]
async fn a_client_that_reads_late_gets_every_answer() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    for id in 0..1000 {
        client.says(request(id, "ping")).await;
        client.types(b"nonsense").await;
    }
    let (mut answers, mut nonsense) = (vec![], 0);
    while answers.len() + nonsense < 2000 {
        match client.hears().await["id"].as_u64() {
            Some(id) => answers.push(id),
            None => nonsense += 1,
        }
    }
    answers.sort_unstable();
    assert!(answers.into_iter().eq(0..1000));
    assert!(app.heard().len() >= 64);
}
