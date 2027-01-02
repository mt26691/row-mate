//! How it finds the app: closed, open, on another port, and not there any more.

use std::{fs, time::Duration};

use serde_json::json;
use tokio::{
    io::AsyncReadExt,
    net::TcpListener,
    net::UnixListener,
    time::{sleep, timeout},
};

use crate::support::{App, Client, Folder, call, refusal, request, soon};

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
    let heard = app.heard();
    assert!(heard[0].has("mcp-protocol-version: 2025-06-18"));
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
    app.says_once(&format!("{port}\n"));
    client.says(call(1, "a")).await;
    let (mut came, _) = soon(stranger.accept()).await.unwrap();
    let mut heard = vec![];
    soon(came.read_to_end(&mut heard)).await.unwrap();
    assert_eq!(heard, b"");
    assert_eq!(client.hears().await["result"]["is"], "tools/call");
    assert_eq!(app.heard().len(), 1);

    app.says(&format!("{port}\n"));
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
        ("0\n", silent),
        ("70000\n", silent),
        ("-1\n", silent),
        ("7433", silent),
        ("7433\n7434\n", silent),
        ("7433 \n", silent),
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
