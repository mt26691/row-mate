//! How it finds the app: closed, open, on another port, and not there any more.

use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde_json::json;
use tokio::{
    io::AsyncReadExt,
    net::TcpListener,
    net::UnixListener,
    time::{sleep, timeout},
};

use crate::support::{App, Client, Folder, Heard, call, opening, refusal, reply, request, soon};

const CLOSED: [&str; 2] = ["Tandem is not open.", "Open Tandem, then try again."];

#[tokio::test]
async fn while_tandem_is_closed_each_call_says_so() {
    let folder = Folder::new();
    let mut client = Client::start(&folder);
    let says_so = json!({
        "code": "source_unavailable",
        "message": CLOSED[0],
        "hint": CLOSED[1],
        "retry": "after_change",
    });
    for id in 1..4 {
        // The agent reads what a tool returns. Of an error of the protocol many clients show it little.
        let answer = client.asks(call(id, "tab_read")).await;
        assert_eq!(answer["id"], id);
        assert_eq!(refusal(&answer), says_so);
    }
    for method in ["tools/list", "server/discover", "ping"] {
        let answer = client.asks(request(method, method)).await;
        assert_eq!(answer["id"], method);
        assert_eq!(answer["error"]["data"], says_so);
        // This is what a client shows to the human.
        assert_eq!(answer["error"]["message"], CLOSED.join(" "));
    }
    assert!(!folder.path().exists(), "it makes nothing of its own");
}

/// A client that gets no handshake gives the server up until somebody starts it again.
#[tokio::test]
async fn a_client_that_was_there_first_gets_its_tools_when_tandem_opens() {
    let folder = Folder::new();
    let mut client = Client::start(&folder);
    let greeting = client.greets("2025-06-18").await;
    let result = &greeting["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(
        result["capabilities"],
        json!({"tools": {"listChanged": true}})
    );
    assert_eq!(result["serverInfo"]["name"], "Tandem");
    let list = client.asks(request(1, "tools/list")).await;
    assert_eq!(list["error"]["data"]["code"], "source_unavailable");

    let app = App::that_answers(&folder).await;
    let news = client.hears().await;
    assert_eq!(news["method"], "notifications/tools/list_changed");
    assert!(news.get("id").is_none());
    let list = client.asks(request(2, "tools/list")).await;
    assert_eq!(list["result"]["is"], "tools/list");
    let asked = app.heard().pop().unwrap();
    assert!(asked.has("mcp-protocol-version: 2025-06-18"));
}

/// It is open and cannot answer the greeting. If the news came then, the client would ask once more for nothing.
#[tokio::test]
async fn a_client_gets_its_tools_when_the_port_has_recovered_and_not_before() {
    let busy = r#"{"jsonrpc":"2.0","error":{"code":-32001,"message":"no","data":{"code":"source_unavailable","message":"no","hint":"no","retry":"after_change"}}}"#;
    tokio::join!(
        recovers_from(503, busy),
        recovers_from(429, "Too many requests of this agent."),
        recovers_from(403, ""),
        recovers_from(500, ""),
        recovers_from(200, ""),
    );
}

async fn recovers_from(status: u16, words: &'static str) {
    let folder = Folder::new();
    let is_well = Arc::new(AtomicBool::new(false));
    let well = is_well.clone();
    let app = App::open(&folder, move |heard, mut client| {
        let is_well = well.load(Ordering::SeqCst);
        async move {
            let (status, answer) = if is_well {
                let result = json!({"protocolVersion": "2025-11-25"});
                let answer = json!({"id": heard.json()["id"], "result": result});
                (200, answer.to_string())
            } else {
                (status, words.to_owned())
            };
            let kind = if answer.starts_with('{') {
                "application/json"
            } else {
                ""
            };
            reply(&mut client, status, kind, &answer).await;
        }
    })
    .await;
    let mut client = Client::start(&folder);
    let greeting = client.greets("2025-11-25").await;
    assert_eq!(
        greeting["result"]["serverInfo"]["name"], "Tandem",
        "{status}"
    );
    let list = client.asks(request(1, "tools/list")).await;
    assert!(list["error"].is_object(), "{status}: {list}");
    // The greeting, its end, the question for the tools, and one more greeting that did not work.
    app.has_heard(4).await;
    is_well.store(true, Ordering::SeqCst);
    let news = client.hears().await;
    assert_eq!(
        news["method"], "notifications/tools/list_changed",
        "{status}"
    );
    assert_eq!(app.heard().last().unwrap().json()["method"], "initialize");
    let list = client.asks(request(2, "tools/list")).await;
    assert!(list["result"].is_object(), "{status}: {list}");
}

/// Each greeting with a token that Tandem does not know is counted, and the human sees a notice.
#[tokio::test]
async fn a_token_that_was_revoked_meanwhile_is_not_shown_again_and_again() {
    let folder = Folder::new();
    let mut client = Client::start(&folder);
    client.greets("2025-11-25").await;
    let app = App::open(&folder, |_, mut client| async move {
        let error = r#"{"jsonrpc":"2.0","error":{"code":-32001,"message":"no","data":{"code":"not_allowed","message":"no","hint":"no","retry":"no"}}}"#;
        reply(&mut client, 401, "application/json", error).await;
    })
    .await;
    app.has_heard(1).await;
    // It looks every two seconds.
    sleep(Duration::from_millis(2500)).await;
    let greets = |heard: &Heard| heard.json()["method"] == "initialize";
    assert_eq!(app.heard().into_iter().filter(greets).count(), 1);
}

#[tokio::test]
async fn a_version_that_the_handshake_never_had_is_answered_with_the_last_one_that_did() {
    let mut client = Client::start(&Folder::new());
    let greeting = client.greets("2031-01-01").await;
    assert_eq!(greeting["result"]["protocolVersion"], "2025-11-25");
}

#[tokio::test]
async fn it_follows_tandem_to_another_port_and_through_a_restart() {
    let folder = Folder::new();
    let mut app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let works = json!({"is": "tools/call"});
    assert_eq!(client.asks(call(1, "a")).await["result"], works);

    let before = app.port();
    app.takes_another_port().await;
    assert_ne!(app.port(), before);
    assert_eq!(client.asks(call(2, "a")).await["result"], works);

    app.ends().await;
    assert!(folder.path().join("tandem.sock").exists());
    let answer = client.asks(call(3, "a")).await;
    assert_eq!(refusal(&answer)["message"], CLOSED[0]);

    let app = App::that_answers(&folder).await;
    assert_eq!(client.asks(call(4, "a")).await["result"], works);
    assert_eq!(app.heard().len(), 1);
}

/// Whoever listens where Tandem once did gets no token.
#[tokio::test]
async fn nobody_else_is_called() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    client.asks(call(1, "a")).await;
    let port = app.port();
    app.ends().await;
    let stranger = soon(async {
        loop {
            // It is free a moment after the app has gone.
            match TcpListener::bind(("127.0.0.1", port)).await {
                Ok(stranger) => break stranger,
                Err(_) => sleep(Duration::from_millis(5)).await,
            }
        }
    })
    .await;
    client.asks(call(2, "a")).await;
    let came = timeout(Duration::from_millis(200), stranger.accept()).await;
    assert!(came.is_err());
}

/// Tandem has closed its port after it was asked, and somebody else has it when the connection is made.
#[tokio::test]
async fn who_takes_the_port_in_the_last_moment_gets_nothing() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let stranger = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = stranger.local_addr().unwrap().port();
    app.says_once(&opening(port));
    client.says(call(1, "a")).await;
    let (mut came, _) = soon(stranger.accept()).await.unwrap();
    let mut heard = vec![];
    soon(came.read_to_end(&mut heard)).await.unwrap();
    assert_eq!(heard, b"");
    assert_eq!(client.hears().await["result"]["is"], "tools/call");
    assert_eq!(app.heard().len(), 1);

    app.says(&opening(port));
    app.says_once("none\n");
    drop(stranger);
    let refused = refusal(&client.asks(call(2, "a")).await);
    assert_eq!(
        refused["message"],
        "Tandem is open, but takes no calls from agents."
    );
    let refused = refusal(&client.asks(call(3, "a")).await);
    assert_eq!(refused["message"], "Tandem does not answer.");
}

/// Tandem has closed the port after it was asked. Somebody took the connection and went, and Tandem has the same port
/// again. Without the mark both answers would be the same.
#[tokio::test]
async fn who_had_the_port_between_two_openings_gets_nothing() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let stranger = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = stranger.local_addr().unwrap().port();
    app.says_once(&opening(port));
    app.says(&opening(port));
    client.says(call(1, "a")).await;
    let (mut came, _) = soon(stranger.accept()).await.unwrap();
    // From now on it is the port of Tandem, and whoever comes next is right there.
    let mut heard = vec![];
    soon(came.read_to_end(&mut heard)).await.unwrap();
    assert_eq!(heard, b"");
    let (mut came, _) = soon(stranger.accept()).await.unwrap();
    let mut first = [0; 9];
    soon(came.read_exact(&mut first)).await.unwrap();
    assert_eq!(&first, b"POST /mcp");
}

/// Off, not needed, or taken by another program. Whatever is no answer comes from a Tandem that is just ending, or that
/// does not know the word yet.
#[tokio::test]
async fn without_a_port_it_says_that_tandem_takes_no_calls() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    let none = "Tandem is open, but takes no calls from agents.";
    let silent = "Tandem does not answer.";
    let all = [
        ("none\n", none),
        ("", silent),
        ("none", silent),
        ("0 a1\n", silent),
        ("70000 a1\n", silent),
        ("-1 a1\n", silent),
        ("7433 a1", silent),
        ("7433 a1\n7434 a2\n", silent),
        ("7433 \n", silent),
        ("7433 a1 a2\n", silent),
        // Without a mark nobody knows whether the port was closed meanwhile.
        ("7433\n", silent),
    ];
    for (says, message) in all {
        app.says(says);
        let answer = client.asks(call(says, "a")).await;
        let refusal = refusal(&answer);
        assert_eq!(refusal["code"], "source_unavailable");
        assert_eq!(refusal["retry"], "after_change");
        assert_eq!(refusal["message"], message, "{says:?}");
    }
    assert!(app.heard().is_empty());
}

#[tokio::test]
async fn a_tandem_that_hangs_is_not_waited_for() {
    let folder = Folder::new();
    let _hangs: UnixListener = folder.socket();
    let mut client = Client::start(&folder);
    let refusal = refusal(&client.asks(call(1, "a")).await);
    assert_eq!(refusal["code"], "source_unavailable");
    assert_eq!(refusal["message"], "Tandem does not answer.");
}

#[tokio::test]
async fn the_folder_may_be_deeper_than_the_way_to_a_socket() {
    let folder = Folder::deep();
    assert!(folder.path().as_os_str().len() > 150);
    let _app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    for id in 1..3 {
        assert_eq!(
            client.asks(call(id, "a")).await["result"]["is"],
            "tools/call"
        );
    }
}

#[tokio::test]
async fn the_folder_may_come_and_go() {
    let folder = Folder::new();
    let app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    client.asks(call(1, "a")).await;
    app.ends().await;
    fs::remove_dir_all(folder.path()).unwrap();
    let answer = client.asks(call(2, "a")).await;
    assert_eq!(refusal(&answer)["message"], CLOSED[0]);
    let _app = App::that_answers(&folder).await;
    assert_eq!(
        client.asks(call(3, "a")).await["result"]["is"],
        "tools/call"
    );
}
