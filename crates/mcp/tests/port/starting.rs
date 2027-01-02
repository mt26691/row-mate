//! Where the server listens, and when it stops.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, UdpSocket};
use std::thread;
use std::time::Duration;

use tandem_mcp::{Server, StartError};
use tokio::net::TcpStream;
use tokio::time::sleep;

use crate::support::{Line, Tandem, ask, good, open, start};

/// Where a neighbour in the network would reach this machine, if it has a network. Nothing is sent to find out.
fn outside() -> Option<SocketAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    socket.local_addr().ok()
}

#[tokio::test]
async fn it_listens_on_the_loopback_address_only() {
    let (_tandem, server, token) = open();
    let port = server.port();
    assert_eq!(ask(port, &good(port, &token)).await.status, 200);

    let others = [
        Some((Ipv6Addr::LOCALHOST, port).into()),
        // The whole network 127.0.0.0/8 is this machine on Linux, so this finds a server that listens everywhere.
        Some((Ipv4Addr::new(127, 0, 0, 2), port).into()),
        outside().map(|outside| (outside.ip(), port).into()),
    ];
    for other in others.into_iter().flatten() {
        let other: SocketAddr = other;
        assert!(TcpStream::connect(other).await.is_err(), "{other}");
    }
}

/// `app` shows it with the number, and the human picks another one.
#[tokio::test]
async fn a_port_that_is_taken_is_named() {
    let (tandem, server, token) = open();
    let taken = server.port();
    let again = Server::start(tandem.view(), taken);
    let error = again.unwrap_err();
    assert_eq!(error, StartError::PortTaken(taken));
    assert!(error.to_string().contains(&taken.to_string()));
    assert_eq!(ask(taken, &good(taken, &token)).await.status, 200);

    let another = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let taken = another.local_addr().unwrap().port();
    let refused = Server::start(tandem.view(), taken);
    assert_eq!(refused.unwrap_err(), StartError::PortTaken(taken));
}

/// The switch in the settings, pressed twice.
#[tokio::test(flavor = "multi_thread")]
async fn the_port_is_free_as_soon_as_it_has_stopped() {
    let (tandem, mut server, token) = open();
    let port = server.port();
    for _ in 0..20 {
        let mut line = Line::to(port).await;
        line.say(&good(port, &token)).await;
        assert_eq!(line.hear().await.unwrap().status, 200);
        let mut silent = Line::to(port).await;
        let mut sending = Line::to(port).await;
        sending.say("POST /mcp HTTP/1.1\r\n").await;

        server.stop().await;
        for line in [&mut line, &mut silent, &mut sending] {
            assert!(line.is_closed().await);
        }
        assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
        server = Server::start(tandem.view(), port).unwrap();
    }
}

#[tokio::test]
async fn it_ends_when_it_is_dropped() {
    let (_tandem, server, _) = open();
    let port = server.port();
    let mut line = Line::to(port).await;
    drop(server);
    assert!(line.is_closed().await);
    while TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
        sleep(Duration::from_millis(10)).await;
    }
}

/// The window starts it, and its thread belongs to no runtime.
#[tokio::test]
async fn it_starts_from_any_thread() {
    let mut tandem = Tandem::new();
    let (_, token) = tandem.connect_agent();
    let view = tandem.view();
    let started = thread::spawn(move || Server::start(view, 0).unwrap());
    let server = started.join().unwrap();
    let port = server.port();
    assert_eq!(ask(port, &good(port, &token)).await.status, 200);

    // Two at once are two doors to the same room.
    let second = start(&tandem);
    assert_eq!(
        ask(second.port(), &good(second.port(), &token))
            .await
            .status,
        200
    );
}

/// What an agent sends is read beside everything that the human waits for.
#[tokio::test]
async fn it_answers_while_the_threads_of_the_human_are_busy() {
    let (_tandem, server, token) = open();
    let port = server.port();
    let mut line = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    line.write_all(good(port, &token).as_bytes()).unwrap();
    // The test has one thread for all its tasks, and waits here without giving it back.
    let mut first = [0; 12];
    line.read_exact(&mut first).unwrap();
    assert_eq!(&first, b"HTTP/1.1 200");
}
