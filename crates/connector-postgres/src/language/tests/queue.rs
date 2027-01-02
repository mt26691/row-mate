//! Who goes first on the one thread that parses.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use crate::language::later;
use crate::language::parser::{Queue, Turn, tokens};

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

#[test]
fn a_person_does_not_wait_behind_an_agent() {
    let queue = Queue::new();
    let (did, done) = channel();
    for (who, turn) in [
        ("agent 1", Turn::Later),
        ("agent 2", Turn::Later),
        ("person 1", Turn::First),
        ("agent 3", Turn::Later),
        ("person 2", Turn::First),
    ] {
        let did = did.clone();
        queue.add(turn, move || did.send(who).unwrap());
    }
    for _ in 0..5 {
        queue.next()();
    }
    let order: Vec<_> = done.try_iter().collect();
    let expected = ["person 1", "person 2", "agent 1", "agent 2", "agent 3"];
    assert_eq!(order, expected);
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
