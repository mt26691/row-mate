//! Clients that take their time, and clients that send too much.

use std::time::{Duration, Instant};

use tokio::time::sleep;

use crate::support::{Line, ask, good, open, request};

/// How long we wait for somebody, as the server does, and a busy machine on top.
const PATIENCE: Duration = Duration::from_secs(5);
const LATE: Duration = Duration::from_secs(15);

fn in_time(before: Instant) {
    let waited = before.elapsed();
    assert!(waited > PATIENCE - Duration::from_millis(100), "{waited:?}");
    assert!(waited < LATE, "{waited:?}");
}

#[tokio::test]
async fn whoever_says_nothing_is_sent_away() {
    let (_tandem, server, _) = open();
    let before = Instant::now();
    let mut line = Line::to(server.port()).await;
    assert!(line.is_closed().await);
    in_time(before);
}

/// Every byte comes soon after the one before, so a limit for each of them would not help.
#[tokio::test]
async fn a_head_that_never_ends_is_not_waited_for() {
    let (_tandem, server, token) = open();
    let before = Instant::now();
    let mut line = Line::to(server.port()).await;
    let request = good(server.port(), &token);
    for byte in request.chars().take(12) {
        line.say(&byte.to_string()).await;
        sleep(Duration::from_millis(500)).await;
    }
    assert!(line.is_closed().await);
    in_time(before);
}

#[tokio::test]
async fn a_body_that_never_ends_is_not_waited_for() {
    let (_tandem, server, token) = open();
    let before = Instant::now();
    let mut line = Line::to(server.port()).await;
    let request = good(server.port(), &token);
    let (most, _) = request.split_at(request.len() - 1);
    line.say(most).await;
    let heard = line.hear().await.unwrap();
    assert_eq!(heard.status, 408);
    assert!(heard.body.contains("too long"), "{}", heard.body);
    in_time(before);
    assert!(line.is_closed().await);
}

/// Nobody waits for the rest, which would never come.
#[tokio::test]
async fn whoever_stops_in_the_middle_is_let_go_at_once() {
    let (_tandem, server, token) = open();
    let request = good(server.port(), &token);
    let end_of_head = request.find("\r\n\r\n").unwrap() + 4;
    for (said, answer) in [
        (20, None),
        (end_of_head, Some(400)),
        (request.len() - 1, Some(400)),
    ] {
        let before = Instant::now();
        let mut line = Line::to(server.port()).await;
        line.say(&request[..said]).await;
        line.stop_speaking().await;
        // It can still listen.
        let heard = line.hear().await;
        assert_eq!(heard.as_ref().map(|heard| heard.status), answer);
        assert!(heard.is_none_or(|heard| heard.body.contains("too early")));
        assert!(before.elapsed() < PATIENCE);
    }
}

/// It hears why, although it is still sending when the answer is ready.
#[tokio::test]
async fn a_body_that_is_too_large_is_refused_with_the_limit() {
    const MOST: usize = 256 * 1024;
    let (_tandem, server, token) = open();
    let port = server.port();
    let request = good(port, &token);
    let (head, _) = request.split_once("Content-Length").unwrap();
    let (_, usual) = request.split_once("\r\n\r\n").unwrap();
    let most = format!("{usual}{}", " ".repeat(MOST - usual.len()));
    let most = format!("{head}Content-Length: {MOST}\r\n\r\n{most}");
    assert_eq!(ask(port, &most).await.status, 200);

    let body = " ".repeat(MOST + 1);
    let announced = format!("Content-Length: {}\r\n\r\n{body}", body.len());
    let chunked = format!(
        "Transfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n",
        body.len()
    );
    for rest in [announced, chunked] {
        let heard = ask(port, &format!("{head}{rest}")).await;
        assert_eq!(heard.status, 413);
        assert!(heard.body.contains("256 KiB"), "{}", heard.body);
    }
}

/// The answer must reach somebody whose token was revoked, whatever it was about to send.
#[tokio::test]
async fn a_refused_client_hears_it_although_it_sends_a_lot() {
    let (_tandem, server, _) = open();
    let port = server.port();
    for _ in 0..20 {
        let mut line = Line::to(port).await;
        let request = request(port, "Authorization: Bearer x\r\n");
        let (head, _) = request.split_once("Content-Length").unwrap();
        line.say(&format!("{head}Content-Length: 3000000\r\n\r\n"))
            .await;
        line.say(&" ".repeat(3_000_000)).await;
        assert_eq!(line.hear().await.unwrap().status, 401);
    }
}

#[tokio::test]
async fn a_head_that_is_too_large_is_refused() {
    let (_tandem, server, token) = open();
    let port = server.port();
    let many = "X-Many: 1\r\n".repeat(200);
    let long = format!("X-Long: {}\r\n", "x".repeat(100_000));
    for lines in [many, long] {
        let request = good(port, &token).replacen("Accept", &format!("{lines}Accept"), 1);
        let heard = ask(port, &request).await;
        assert_eq!((heard.status, heard.body.as_str()), (431, ""));
    }
}
