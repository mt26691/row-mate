//! Many at once. Whoever has a token must not notice them.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tandem_core::Secret;
use tokio::task::JoinSet;

use crate::support::{Line, ask, good, open};

/// Nobody is held back for so long.
const AT_ONCE: Duration = Duration::from_millis(900);

/// Fewer than files that a program may have open on macOS, where both ends count for this test.
const HELD: usize = 90;

/// The best of a few, because the machine can be busy with something else.
async fn is_answered_at_once(port: u16, token: &Secret) {
    let mut best = Duration::MAX;
    for _ in 0..10 {
        let before = Instant::now();
        assert_eq!(ask(port, &good(port, token)).await.status, 200);
        best = best.min(before.elapsed());
        if best < AT_ONCE {
            return;
        }
    }
    panic!("{best:?}");
}

#[tokio::test]
async fn a_thousand_connections_that_say_nothing_do_not_keep_a_client_out() {
    let (_tandem, server, token) = open();
    let port = server.port();
    let mut known = Line::to(port).await;
    known.say(&good(port, &token)).await;
    assert_eq!(known.hear().await.unwrap().status, 200);

    let mut first = Line::to(port).await;
    let before = Instant::now();
    let mut silent = VecDeque::new();
    for number in 1..=1000 {
        silent.push_back(Line::to(port).await);
        if silent.len() > HELD {
            silent.pop_front();
        }
        if number % 100 == 0 {
            is_answered_at_once(port, &token).await;
        }
    }
    // It had to make room, long before its time was over. Nobody is closed for being silent after a token that we know.
    if before.elapsed() < Duration::from_secs(4) {
        assert!(first.is_closed().await);
        assert!(before.elapsed() < Duration::from_secs(5));
    }
    known.say(&good(port, &token)).await;
    assert_eq!(known.hear().await.unwrap().status, 200);
}

/// Each of them holds back the end of a request for as long as it may, and comes again.
#[tokio::test]
async fn one_agent_cannot_keep_another_one_out() {
    let (mut tandem, server, token) = open();
    let (_, other) = tandem.connect_agent();
    let port = server.port();
    let whole = good(port, &token);
    let (almost, _) = whole.split_at(whole.len() - 5);
    let mut slow = vec![];
    for _ in 0..3 {
        for _ in 0..HELD {
            let mut line = Line::to(port).await;
            line.say(almost).await;
            slow.push(line);
        }
        slow.drain(..slow.len() - HELD);
        is_answered_at_once(port, &other).await;
        // Nor itself: what it sends now has the place of what it has not finished.
        is_answered_at_once(port, &token).await;
    }
}

/// An agent that never closes a connection locks out neither itself nor another one.
#[tokio::test]
async fn known_clients_make_room_too() {
    let (mut tandem, server, token) = open();
    let (_, other) = tandem.connect_agent();
    let port = server.port();
    let mut lines = vec![];
    for _ in 0..HELD {
        let mut line = Line::to(port).await;
        line.say(&good(port, &token)).await;
        assert_eq!(line.hear().await.unwrap().status, 200);
        lines.push(line);
    }
    assert_eq!(ask(port, &good(port, &other)).await.status, 200);
    assert!(lines[0].is_closed().await);
    let last = lines.last_mut().unwrap();
    last.say(&good(port, &token)).await;
    assert_eq!(last.hear().await.unwrap().status, 200);
}

#[tokio::test]
async fn ten_wrong_tokens_in_a_minute_slow_down_the_next_wrong_ones_only() {
    let (_tandem, server, token) = open();
    let port = server.port();
    let wrong = good(port, &Secret::new("wrong"));

    let before = Instant::now();
    for _ in 0..10 {
        assert_eq!(ask(port, &wrong).await.status, 401);
    }
    assert!(
        before.elapsed() < Duration::from_secs(8),
        "none of them waits"
    );

    // No token is not a wrong one: a client that asks how to sign in does that.
    let without = wrong.replacen("Authorization", "X-Nothing", 1);
    let before = Instant::now();
    for _ in 0..5 {
        assert_eq!(ask(port, &without).await.status, 401);
    }
    assert!(before.elapsed() < Duration::from_secs(4));

    let mut slowed = JoinSet::new();
    for _ in 0..30 {
        let wrong = wrong.clone();
        slowed.spawn(async move {
            let before = Instant::now();
            assert_eq!(ask(port, &wrong).await.status, 401);
            before.elapsed()
        });
    }
    is_answered_at_once(port, &token).await;
    for waited in slowed.join_all().await {
        assert!(waited > AT_ONCE, "{waited:?}");
    }
    is_answered_at_once(port, &token).await;
}
