//! Who goes first on the one thread that parses.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::language::{later, parser::tokens};

/// Keeps the thread busy until the sender is dropped. The receiver says when it has begun.
fn block() -> (Sender<()>, Receiver<()>) {
    let (go_on, wait) = channel::<()>();
    let (begun, has_begun) = channel();
    tokio::spawn(later(move || {
        begun.send(()).unwrap();
        let _ = wait.recv();
    }));
    (go_on, has_begun)
}

#[tokio::test]
async fn a_person_does_not_wait_behind_an_agent() {
    let (go_on, has_begun) = block();
    tokio::task::spawn_blocking(move || has_begun.recv())
        .await
        .unwrap()
        .unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    let agents = (0..40).map(|_| {
        let order = order.clone();
        tokio::spawn(later(move || order.lock().unwrap().push("agent")))
    });
    let agents: Vec<_> = agents.collect();
    // They are asked for only once they run.
    tokio::task::yield_now().await;
    let person = {
        let order = order.clone();
        thread::spawn(move || {
            let tokens = tokens("select 1").map(|tokens| tokens.len());
            order.lock().unwrap().push("person");
            tokens
        })
    };
    thread::sleep(Duration::from_millis(50));
    drop(go_on);
    let tokens = tokio::task::spawn_blocking(move || person.join().unwrap());
    assert_eq!(tokens.await.unwrap(), Some(2));
    for agent in agents {
        assert!(agent.await.unwrap().is_some());
    }
    let order = order.lock().unwrap();
    let place = order.iter().position(|who| *who == "person").unwrap();
    // It hears of its answer a little after the thread has gone on.
    assert!(order.len() == 41 && place < 35, "{place}");
}

#[tokio::test]
async fn what_nobody_waits_for_is_not_done() {
    let (go_on, has_begun) = block();
    tokio::task::spawn_blocking(move || has_begun.recv())
        .await
        .unwrap()
        .unwrap();
    let (did, done) = channel();
    for at in 0..40 {
        let did = did.clone();
        let work = later(move || did.send(at).unwrap());
        // It gets in line, and then nobody asks any more.
        let waits = tokio::time::timeout(Duration::from_millis(1), work).await;
        assert!(waits.is_err());
    }
    drop((did, go_on));
    // Ends when everything that holds a sender is gone.
    let done = tokio::task::spawn_blocking(move || done.iter().collect::<Vec<i32>>());
    assert_eq!(done.await.unwrap(), Vec::<i32>::new());
}

/// Nothing of this ends the thread, and it can ask itself.
#[tokio::test]
async fn whoever_has_the_thread_can_use_the_parser() {
    let broken = later(|| assert!(tokens("select 'a").is_some()));
    assert!(broken.await.is_none());
    let count = later(|| tokens("select 1").map(|tokens| tokens.len()));
    assert_eq!(count.await, Some(Some(2)));
}
