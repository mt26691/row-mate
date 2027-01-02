//! Who stops waiting, and what ends with them.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serde_json::json;
use tokio::{io::AsyncReadExt, sync::Notify, time::sleep};

use crate::support::{App, Client, Folder, call, request, soon};

/// An app that never answers a tool, and that says when somebody has stopped waiting for it.
pub async fn that_waits(folder: &Folder) -> (App, Arc<Notify>) {
    let gone = Arc::new(Notify::new());
    let tell = gone.clone();
    let app = App::open(folder, move |heard, mut client| {
        let tell = tell.clone();
        async move {
            let asked = heard.json();
            if asked["method"] == "tools/call" {
                let mut nothing = [0];
                assert!(!matches!(client.read(&mut nothing).await, Ok(1..)));
                tell.notify_one();
            } else {
                let answer = json!({"id": asked["id"], "result": {}}).to_string();
                crate::support::reply(&mut client, 200, "application/json", &answer).await;
            }
        }
    })
    .await;
    (app, gone)
}

/// The port hears it by the end of the connection, and the client gets no answer any more.
#[tokio::test]
async fn a_request_that_is_cancelled_is_not_waited_for() {
    let folder = Folder::new();
    let (app, gone) = that_waits(&folder).await;
    let mut client = Client::start(&folder);
    client.says(call("a", "result_wait")).await;
    client.says(call(1, "result_wait")).await;
    app.has_heard(2).await;
    let cancel = |id| json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}});
    // There is no request with this id, and `1` is not `"1"`.
    client.says(cancel(json!("1"))).await;
    client.says(cancel(json!("a"))).await;
    soon(gone.notified()).await;
    assert_eq!(client.asks(request(2, "ping")).await["id"], 2);
    client.says(cancel(json!(1))).await;
    soon(gone.notified()).await;

    // Of one id there can be several ways to write it, and another number can look like it to a program that counts.
    client
        .types(br#"{"id":"\u0062","method":"tools/call"}"#)
        .await;
    client
        .types(br#"{"id":12345678901234567890123,"method":"tools/call"}"#)
        .await;
    app.has_heard(5).await;
    client
        .types(br#"{"method":"notifications/cancelled","params":{"requestId":"b"}}"#)
        .await;
    soon(gone.notified()).await;
    client.types(br#"{"method":"notifications/cancelled","params":{"requestId":12345678901234567890124}}"#).await;
    assert_eq!(client.asks(request(3, "ping")).await["id"], 3);
    client.types(br#"{"method":"notifications/cancelled","params":{"requestId":12345678901234567890123}}"#).await;
    soon(gone.notified()).await;
}

#[tokio::test]
async fn the_end_of_the_client_is_the_end_of_everything() {
    let folder = Folder::new();
    let (app, gone) = that_waits(&folder).await;
    let mut client = Client::start(&folder);
    client.says(call(1, "result_wait")).await;
    app.has_heard(1).await;
    let since = Instant::now();
    client.stops_speaking();
    assert!(client.ends().await.success());
    // A client waits for two seconds before it uses force. Here the machine may be busy.
    assert!(since.elapsed() < Duration::from_secs(20));
    soon(gone.notified()).await;
    assert_eq!(client.hears_text().await, None);
}

/// As in `printf … | tandem mcp`.
#[tokio::test]
async fn what_was_asked_just_before_the_end_is_still_answered() {
    let folder = Folder::new();
    let _app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    client
        .types_on(request(1, "ping").to_string().as_bytes())
        .await;
    client.stops_speaking();
    assert_eq!(client.hears().await["id"], 1);
    assert_eq!(client.hears_text().await, None);
    assert!(client.ends().await.success());
}

#[tokio::test]
async fn it_ends_when_nobody_reads_its_answers() {
    let folder = Folder::new();
    let _app = App::that_answers(&folder).await;
    let mut client = Client::start(&folder);
    client.stops_listening();
    // Something that another test starts just now can hold the other end for a moment, and then nothing is wrong with the
    // first answer.
    while client.takes(&request(1, "ping")).await {
        sleep(Duration::from_millis(5)).await;
    }
    client.ends().await;
}

#[tokio::test]
async fn it_ends_while_it_waits_for_tandem() {
    let mut client = Client::start(&Folder::new());
    client.greets("2025-11-25").await;
    client.stops_speaking();
    assert!(client.ends().await.success());
}
