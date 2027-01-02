use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rustls::version::{TLS12, TLS13};
use socket2::{Domain, SockAddr, Socket, Type};
use tandem_connector_api::{
    ConnectCause, ConnectError, Connector, PostgresConfig, RunError, RunLimits, Secret, Session,
    SourceConfig, Statement, TlsMode, TlsReport,
};
use tandem_testkit::{Collector, DifficultServer};
use tokio::net::{TcpSocket, TcpStream};
use tokio::runtime::Handle;
use tokio::time::timeout;

use super::super::tls::Tls;
use super::super::way::{Address, Way, reach};
use super::super::{Deadline, LIMIT, open};
use super::certificates::{AUTHORITY, Certificates, Version, made};
use super::server::{Client, Server, message, refuse, request, welcome};
use crate::PostgresConnector;
use crate::session::PostgresSession;
use crate::sources::Places;

/// For steps that never end. Long enough for a busy machine to get through the steps before.
const SHORT: Duration = Duration::from_secs(1);

const PASSWORD: &str = "marker7Qx";
const ROLE: &str = "role-marker";
const DATABASE: &str = "database-marker";

fn config(port: u16, tls: TlsMode) -> PostgresConfig {
    PostgresConfig {
        host: "localhost".into(),
        port,
        database: DATABASE.into(),
        role: ROLE.into(),
        schema: None,
        tls,
        authority: None,
        instance: None,
    }
}

fn trusting(authority: PathBuf, port: u16, tls: TlsMode) -> PostgresConfig {
    PostgresConfig {
        authority: Some(authority),
        ..config(port, tls)
    }
}

fn nowhere() -> Places {
    Places::new(None, |_| None)
}

async fn open_within(
    to: &PostgresConfig,
    limit: Duration,
) -> Result<PostgresSession, ConnectError> {
    open(to, Some(&Secret::new(PASSWORD)), &nowhere(), limit).await
}

async fn refusal(to: &PostgresConfig) -> ConnectError {
    open_within(to, LIMIT).await.err().expect("an error")
}

/// For a source that trusts our authority.
async fn refusal_of(server: &Server, tls: TlsMode) -> ConnectError {
    let made = made();
    refusal(&trusting(made.file("authority.crt"), server.port, tls)).await
}

/// Whoever only watches the network knows nothing about the source.
fn assert_nothing_leaked(server: &Server) {
    for secret in [PASSWORD, ROLE, DATABASE, "Tandem"] {
        assert!(
            !server.outside.has(secret),
            "{secret} was sent in plain text"
        );
    }
}

// Nobody answers, or not as PostgreSQL does.

#[tokio::test]
async fn a_server_that_says_nothing_is_given_up() {
    let silent = Server::start(async |mut client: Client| client.listen().await).await;
    for (tls, said) in [
        (
            TlsMode::Off,
            "The server did not finish the login within 1s.",
        ),
        (
            TlsMode::Encrypt,
            "The server did not agree on TLS within 1s.",
        ),
    ] {
        let start = Instant::now();
        let error = open_within(&config(silent.port, tls), SHORT)
            .await
            .err()
            .unwrap();
        assert_eq!(error.cause, ConnectCause::Other);
        assert_eq!(error.message, said);
        assert!(start.elapsed() < 3 * SHORT);
    }
}

/// Whoever closes the dialog does not wait any longer, and the server should not either.
#[tokio::test]
async fn giving_up_in_the_middle_hangs_up_and_leaves_no_task() {
    let silent = Server::start(async |mut client: Client| client.listen().await).await;
    let silent_behind_tls = Server::behind_tls(
        made().server("good", &TLS13),
        Vec::new(),
        async |mut client: Client| client.listen().await,
    )
    .await;
    let tasks = Handle::current().metrics().num_alive_tasks();
    for (server, tls, clients) in [
        (&silent, TlsMode::Off, 1),
        (&silent, TlsMode::Encrypt, 2),
        (&silent_behind_tls, TlsMode::Encrypt, 1),
    ] {
        let to = config(server.port, tls);
        let opening = open_within(&to, LIMIT);
        let waited = tokio::time::timeout(Duration::from_millis(200), opening).await;
        assert!(waited.is_err());
        server.until_finished_with(clients).await;
    }
    assert!(silent_behind_tls.inside.has(ROLE));
    assert_eq!(Handle::current().metrics().num_alive_tasks(), tasks);
}

#[tokio::test]
async fn a_server_that_lets_in_and_then_says_nothing_is_given_up() {
    let server = Server::start(async |mut client: Client| client.let_in().await).await;
    let connector = PostgresConnector::with_limit(nowhere(), SHORT);
    let to = SourceConfig::Postgres(config(server.port, TlsMode::Off));
    let error = connector.test(&to, None).await.unwrap_err();
    assert_eq!(error.cause, ConnectCause::Other);
    assert_eq!(
        error.message,
        "The login worked, but the server did not say what is there within 1s."
    );
    server.until_finished_with(1).await;
}

/// Otherwise the log of the server fills with broken connections.
/// It could still arrive, and end a statement that nobody wanted to end.
#[tokio::test]
async fn after_a_cancel_without_an_answer_the_session_is_not_used_again() {
    // It talks to one client after the other, so it never looks at the cancel.
    let server = Server::start(async |mut client: Client| client.let_in().await).await;
    let mut session = open_within(&config(server.port, TlsMode::Off), LIMIT)
        .await
        .unwrap();
    assert!(session.is_ready());
    session.cancel_limit = Duration::from_millis(100);
    session.ask_to_cancel().await;

    let statement = Statement {
        text: "SELECT 1".into(),
    };
    let mut rows = Collector::new();
    let run = session.run(&statement, RunLimits::default(), &mut rows);
    let end = timeout(SHORT, run).await.expect("it was used again");
    assert_eq!(end, Err(RunError::ConnectionLost));
}

#[tokio::test]
async fn a_session_that_is_dropped_says_goodbye() {
    let server = open_to_all(&made(), "good", &TLS13).await;
    let session = open_within(&config(server.port, TlsMode::Encrypt), LIMIT).await;
    drop(session.unwrap());
    server.until_finished_with(1).await;
    assert!(server.inside.bytes().ends_with(b"X\0\0\0\x04"));
}

/// Its queue is full, so the system drops what we send. A firewall does the same.
#[tokio::test]
async fn a_host_that_answers_nothing_is_given_up() {
    let full = TcpSocket::new_v4().unwrap();
    full.bind(([127, 0, 0, 1], 0).into()).unwrap();
    let full = full.listen(1).unwrap();
    let address = full.local_addr().unwrap();
    let mut waiting = Vec::new();
    while let Ok(stream) =
        tokio::time::timeout(Duration::from_millis(200), TcpStream::connect(address)).await
    {
        waiting.push(stream.unwrap());
    }

    let start = Instant::now();
    let to = config(address.port(), TlsMode::VerifyFull);
    let error = open_within(&to, SHORT).await.err().unwrap();
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(
        error.message.starts_with("The server does not answer."),
        "{}",
        error.message
    );
    assert!(start.elapsed() < 3 * SHORT);
}

/// A resolver that does not answer keeps a thread busy. Here the only one that there is.
#[test]
fn a_name_that_is_looked_up_slowly_is_given_up() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let (answer, wait) = mpsc::channel::<()>();
    let error = runtime.block_on(async {
        tokio::task::spawn_blocking(move || wait.recv());
        open_within(&config(1, TlsMode::Off), SHORT)
            .await
            .err()
            .unwrap()
    });
    drop(answer);
    // Not `UnknownHost`, because nobody said so.
    assert_eq!(error.cause, ConnectCause::Other);
    assert_eq!(
        error.message,
        "The name of the host could not be looked up within 1s."
    );
}

#[tokio::test]
async fn a_server_that_hangs_up_at_once_is_told_from_a_closed_port() {
    let server = Server::start(async |_| Ok(())).await;
    for tls in [TlsMode::Off, TlsMode::Encrypt, TlsMode::VerifyFull] {
        let error = refusal_of(&server, tls).await;
        assert_eq!(error.cause, ConnectCause::Other, "{tls:?}");
        assert!(
            error
                .message
                .starts_with("The server closed the connection"),
            "{}",
            error.message
        );
    }
}

#[tokio::test]
async fn another_program_on_the_port_is_called_another_program() {
    let http = b"HTTP/1.1 400 Bad Request\r\n\r\n".as_slice();
    let ssh = b"SSH-2.0-Something\r\n".as_slice();
    // `R` is the first letter of an answer of PostgreSQL too, but this one would be 1.1 GB long.
    let similar = b"REDIS is not here, and this is a longer text".as_slice();
    for (greeting, tls) in [
        (http, TlsMode::Off),
        (http, TlsMode::Encrypt),
        (ssh, TlsMode::Off),
        (similar, TlsMode::Off),
        (similar, TlsMode::Encrypt),
    ] {
        let server = Server::start(async move |mut client: Client| {
            client.say(greeting).await?;
            client.listen().await
        })
        .await;
        let error = refusal_of(&server, tls).await;
        assert_eq!(error.cause, ConnectCause::Other);
        assert_eq!(
            error.message,
            "Something answers on this port, but not as PostgreSQL does."
        );
        assert!(!server.outside.has(PASSWORD));
    }

    // Its first letter happens to mean that the server agrees to TLS.
    let server = Server::start(async move |mut client: Client| {
        client.say(ssh).await?;
        client.listen().await
    })
    .await;
    let error = refusal_of(&server, TlsMode::Encrypt).await;
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(
        error.message.starts_with("The TLS handshake failed: "),
        "{}",
        error.message
    );
    assert_nothing_leaked(&server);
}

#[tokio::test]
async fn an_answer_in_small_pieces_is_understood() {
    let server = Server::start(async |mut client: Client| {
        client.listen_to_start().await?;
        for byte in refuse("3D000", "base inexistante".as_bytes()) {
            client.say(&[byte]).await?;
            tokio::task::yield_now().await;
        }
        client.listen().await
    })
    .await;
    let error = refusal_of(&server, TlsMode::Off).await;
    assert_eq!(error.cause, ConnectCause::UnknownDatabase);
    assert_eq!(error.message, "base inexistante");
}

/// Servers write in their own language, and before the login in their own encoding.
#[tokio::test]
async fn the_code_decides_and_never_the_text() {
    for (code, cause) in [
        ("28P01", ConnectCause::WrongPassword),
        ("3D000", ConnectCause::UnknownDatabase),
        ("53300", ConnectCause::NoFreeSlot),
        ("57P03", ConnectCause::Other),
        ("XX000", ConnectCause::Other),
    ] {
        let server = Server::start(async move |mut client: Client| {
            client.listen_to_start().await?;
            // `ß` and `ü` as ISO 8859-1, which is no UTF-8.
            client
                .say(&refuse(code, b"too many clients: gr\xfc\xdfe"))
                .await?;
            client.listen().await
        })
        .await;
        let error = refusal_of(&server, TlsMode::Off).await;
        assert_eq!(error.cause, cause, "{code}");
        assert_eq!(error.code.as_deref(), Some(code));
        assert!(error.message.starts_with("too many clients"));
    }
}

#[tokio::test]
async fn a_pooler_that_drops_or_refuses_the_settings_is_no_session() {
    for settings in [
        &[][..],
        &[("default_transaction_read_only", "off")],
        &[("server_version", "13.0")],
    ] {
        let dropping = Server::start(async move |mut client: Client| {
            client.listen_to_start().await?;
            client.say(&welcome(settings)).await?;
            client.listen().await
        })
        .await;
        let error = refusal_of(&dropping, TlsMode::Off).await;
        assert_eq!(error.cause, ConnectCause::Other);
        assert!(
            error.message.contains("so it could write"),
            "{}",
            error.message
        );
    }

    // What PgBouncer 1.22 says in front of PostgreSQL 15, if it was told to pass on the search path. It does not.
    let pretending = Server::start(async |mut client: Client| {
        client.listen_to_start().await?;
        let settings = [
            ("default_transaction_read_only", "on"),
            ("search_path", "\"sales\""),
            ("server_version", "15.20"),
        ];
        client.say(&welcome(&settings)).await?;
        client.listen().await
    })
    .await;
    let mut to = config(pretending.port, TlsMode::Off);
    assert!(open_within(&to, LIMIT).await.is_ok());
    to.schema = Some("sales".into());
    let error = refusal(&to).await;
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(
        error.message.contains("leave the schema"),
        "{}",
        error.message
    );

    let refusing = Server::start(async |mut client: Client| {
        client.listen_to_start().await?;
        let text = b"unsupported startup parameter in options: search_path";
        client.say(&refuse("08P01", text)).await?;
        client.listen().await
    })
    .await;
    let error = refusal_of(&refusing, TlsMode::Off).await;
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(error.message.starts_with("unsupported startup parameter"));
    assert!(error.message.contains("PgBouncer"));
}

// What leaves the machine.

#[tokio::test]
async fn a_server_without_tls_gets_nothing() {
    let server = Server::start(async |mut client: Client| {
        client.listen_to_start().await?;
        client.say(b"N").await?;
        client.listen().await
    })
    .await;
    for tls in [
        TlsMode::Encrypt,
        TlsMode::VerifyAuthority,
        TlsMode::VerifyFull,
    ] {
        let error = refusal_of(&server, tls).await;
        assert_eq!(error.cause, ConnectCause::Other);
        assert!(
            error.message.starts_with("The server offers no TLS"),
            "{}",
            error.message
        );
    }
    assert_eq!(
        server.outside.bytes(),
        [0, 0, 0, 8, 4, 210, 22, 47].repeat(3)
    );
}

/// Somebody in the middle answers the question about TLS, and puts a whole login behind it in plain text.
#[tokio::test]
async fn what_comes_before_tls_is_never_read_as_if_it_came_through() {
    let made = made();
    for tls in [
        TlsMode::Encrypt,
        TlsMode::VerifyAuthority,
        TlsMode::VerifyFull,
    ] {
        let server = Server::behind_tls(
            made.server("good", &TLS13),
            welcome(&[("default_transaction_read_only", "on")]),
            async |mut client: Client| client.listen().await,
        )
        .await;
        let error = refusal_of(&server, tls).await;
        assert_eq!(error.cause, ConnectCause::Other);
        assert!(
            error.message.starts_with("The TLS handshake failed: "),
            "{}",
            error.message
        );
        assert_nothing_leaked(&server);
        assert_eq!(server.inside.bytes(), b"");
    }
}

/// A server with this certificate, where everybody gets in.
async fn open_to_all(made: &Certificates, certificate: &str, version: Version) -> Server {
    Server::behind_tls(
        made.server(certificate, version),
        Vec::new(),
        async |mut client: Client| client.let_in().await,
    )
    .await
}

#[tokio::test]
async fn a_certificate_that_does_not_pass_gets_nothing() {
    let made = made();
    use ConnectCause::{BadCertificate, UntrustedCertificate};
    for (certificate, tls, cause, said) in [
        (
            "alone",
            TlsMode::VerifyAuthority,
            UntrustedCertificate,
            "The certificate file of this source does not vouch for the certificate of the server. It was issued by \
             “Nobody”.",
        ),
        (
            "alone-old",
            TlsMode::VerifyAuthority,
            UntrustedCertificate,
            "The certificate file of this source does not vouch for the certificate of the server. It was issued by \
             “Nobody”.",
        ),
        (
            "expired",
            TlsMode::VerifyAuthority,
            BadCertificate,
            "The certificate of the server expired on 2021-02-03.",
        ),
        (
            "early",
            TlsMode::VerifyFull,
            BadCertificate,
            "The certificate of the server is only valid from 2098-01-01 on. The clock of this computer may be wrong.",
        ),
        (
            "elsewhere",
            TlsMode::VerifyFull,
            BadCertificate,
            "The certificate of the server is for db.example.com, 192.0.2.7, and not for localhost.",
        ),
        (
            "nameless",
            TlsMode::VerifyFull,
            BadCertificate,
            "The certificate of the server is not for localhost: it names no host in its alternative names. Give the \
             server one that does, or check only the authority.",
        ),
        (
            "for-authorities",
            TlsMode::VerifyAuthority,
            UntrustedCertificate,
            "The certificate of the server is one for an authority and not for a server. Name this very certificate \
             in the source, or give the server a new one.",
        ),
        (
            "old",
            TlsMode::VerifyAuthority,
            UntrustedCertificate,
            "The certificate of the server has an old format, X.509 version 1. Name this very certificate in the \
             source, or give the server a new one.",
        ),
    ] {
        for version in [&TLS12, &TLS13] {
            let server = open_to_all(&made, certificate, version).await;
            let error = refusal_of(&server, tls).await;
            assert_eq!(error.cause, cause, "{certificate}");
            assert_eq!(error.message, format!("{said} Your password was not sent."));
            assert_nothing_leaked(&server);
            assert_eq!(server.inside.bytes(), b"", "{certificate}");
        }
    }
}

/// Without a file the authorities of the system count, and none of them knows ours.
#[tokio::test]
async fn the_system_does_not_trust_an_authority_of_somebody() {
    let server = open_to_all(&made(), "good", &TLS13).await;
    let error = refusal(&config(server.port, TlsMode::VerifyAuthority)).await;
    assert_eq!(error.cause, ConnectCause::UntrustedCertificate);
    assert_eq!(
        error.message,
        format!(
            "The certificate of the server was issued by “{AUTHORITY}”, and this computer does not know that authority. \
             If you do, name its certificate file in the source. Your password was not sent."
        )
    );
    assert_eq!(server.inside.bytes(), b"");
}

/// The mode without a check included: otherwise the login could not be bound to the certificate.
#[tokio::test]
async fn a_copied_certificate_is_not_enough() {
    let made = made();
    for tls in [TlsMode::Encrypt, TlsMode::VerifyFull] {
        let server = Server::behind_tls(
            made.thief("good"),
            Vec::new(),
            async |mut client: Client| client.listen().await,
        )
        .await;
        let error = refusal_of(&server, tls).await;
        assert_eq!(error.cause, ConnectCause::BadCertificate);
        assert!(
            error.message.contains("could not prove"),
            "{}",
            error.message
        );
        assert_eq!(server.inside.bytes(), b"");
    }
}

#[tokio::test]
async fn a_certificate_that_passes_opens_the_session_and_the_report_says_how() {
    let made = made();
    for (certificate, version, tls, file, said) in [
        (
            "good",
            &TLS13,
            TlsMode::VerifyFull,
            "authority.crt",
            "TLS 1.3",
        ),
        (
            "good",
            &TLS12,
            TlsMode::VerifyFull,
            "authority.crt",
            "TLS 1.2",
        ),
        (
            "elsewhere",
            &TLS13,
            TlsMode::VerifyAuthority,
            "authority.crt",
            "TLS 1.3",
        ),
        // Self-signed, and in the file of the source. That is how a small server is set up.
        ("alone", &TLS13, TlsMode::VerifyFull, "alone.crt", "TLS 1.3"),
        ("alone", &TLS12, TlsMode::VerifyFull, "alone.crt", "TLS 1.2"),
        (
            "alone-old",
            &TLS13,
            TlsMode::VerifyAuthority,
            "alone-old.crt",
            "TLS 1.3",
        ),
        (
            "old",
            &TLS13,
            TlsMode::VerifyAuthority,
            "old.crt",
            "TLS 1.3",
        ),
        (
            "alone",
            &TLS13,
            TlsMode::Encrypt,
            "authority.crt",
            "TLS 1.3",
        ),
        (
            "expired",
            &TLS12,
            TlsMode::Encrypt,
            "authority.crt",
            "TLS 1.2",
        ),
        ("old", &TLS13, TlsMode::Encrypt, "authority.crt", "TLS 1.3"),
    ] {
        let server = open_to_all(&made, certificate, version).await;
        let to = trusting(made.file(file), server.port, tls);
        let session = open_within(&to, LIMIT).await.unwrap();
        let agreed = TlsReport {
            version: said.into(),
            verified: tls != TlsMode::Encrypt,
        };
        assert_eq!(session.tls, Some(agreed), "{certificate} {tls:?}");
        assert!(server.inside.has(ROLE));
        assert_nothing_leaked(&server);
    }
}

/// The human put it into the file, but that does not make it last for ever or fit every host.
#[tokio::test]
async fn a_certificate_that_is_in_the_file_itself_can_still_be_wrong() {
    let made = made();
    for (certificate, tls, said) in [
        (
            "alone-expired",
            TlsMode::VerifyAuthority,
            "expired on 2021-02-03",
        ),
        ("alone-old", TlsMode::VerifyFull, "names no host"),
    ] {
        let server = open_to_all(&made, certificate, &TLS13).await;
        let file = made.file(&format!("{certificate}.crt"));
        let error = refusal(&trusting(file, server.port, tls)).await;
        assert_eq!(error.cause, ConnectCause::BadCertificate);
        assert!(error.message.contains(said), "{}", error.message);
        assert_eq!(server.inside.bytes(), b"");
    }
}

#[tokio::test]
async fn a_certificate_file_that_can_not_be_used_is_named() {
    let made = made();
    let server = open_to_all(&made, "good", &TLS13).await;
    for (name, said) in [
        ("missing.crt", "does not exist"),
        ("empty.crt", "holds no certificate"),
        // The folder itself.
        ("", "cannot be read"),
    ] {
        let file = made.file(name);
        let error = refusal(&trusting(file.clone(), server.port, TlsMode::VerifyFull)).await;
        assert_eq!(error.cause, ConnectCause::UntrustedCertificate);
        assert!(error.message.contains(said), "{}", error.message);
        assert!(error.message.contains(file.to_str().unwrap()));
    }
    assert_nothing_leaked(&server);
}

#[tokio::test]
async fn a_password_goes_in_clear_text_only_to_a_server_that_proved_itself() {
    let plain = Server::start(async |mut client: Client| client.ask_for_clear_text().await).await;
    let error = refusal_of(&plain, TlsMode::Off).await;
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(
        error.message.contains("It was not sent"),
        "{}",
        error.message
    );
    assert!(plain.outside.has(ROLE));
    assert!(!plain.outside.has(PASSWORD));

    let made = made();
    for (tls, is_sent) in [
        (TlsMode::Encrypt, false),
        (TlsMode::VerifyAuthority, true),
        (TlsMode::VerifyFull, true),
    ] {
        let server = Server::behind_tls(
            made.server("good", &TLS13),
            Vec::new(),
            async |mut client: Client| client.ask_for_clear_text().await,
        )
        .await;
        let to = trusting(made.file("authority.crt"), server.port, tls);
        let opened = open_within(&to, LIMIT).await;
        assert_eq!(opened.is_ok(), is_sent, "{tls:?}");
        assert_eq!(server.inside.has(PASSWORD), is_sent, "{tls:?}");
        assert_nothing_leaked(&server);
    }
}

/// An authority of the system gives a certificate to everybody, so without the name it proves nothing.
#[tokio::test]
async fn an_authority_of_the_system_alone_does_not_open_the_way_for_clear_text() {
    let made = made();
    for (tls, file, may) in [
        (TlsMode::VerifyFull, Some("authority.crt"), true),
        (TlsMode::VerifyAuthority, Some("authority.crt"), true),
        (TlsMode::VerifyFull, None, true),
        (TlsMode::VerifyAuthority, None, false),
        (TlsMode::Encrypt, None, false),
    ] {
        let mut to = config(1, tls);
        to.authority = file.map(|file| made.file(file));
        assert_eq!(
            Tls::of(&to).await.unwrap().proves_the_server(),
            may,
            "{to:?}"
        );
    }
}

#[tokio::test]
async fn an_unknown_kind_of_login_is_named() {
    // 7 is Kerberos by GSSAPI.
    let server = Server::start(async |mut client: Client| {
        client.listen_to_start().await?;
        client.say(&request(7)).await?;
        client.listen().await
    })
    .await;
    let error = refusal_of(&server, TlsMode::Off).await;
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(error.message.contains("number 7"), "{}", error.message);
}

// Addresses.

#[tokio::test]
async fn the_next_address_is_tried_and_a_refusal_says_the_most() {
    let server = Server::start(async |mut client: Client| client.listen().await).await;
    let closed = TcpSocket::new_v4().unwrap();
    closed.bind(([127, 0, 0, 1], 0).into()).unwrap();
    let closed = Address::Tcp(closed.local_addr().unwrap());
    let open = Address::Tcp(([127, 0, 0, 1], server.port).into());
    let missing = Address::Socket("/nowhere/.s.PGSQL.1".into());

    let by = Deadline::after(LIMIT);
    let found = reach(vec![closed.clone(), open], by).await;
    assert!(matches!(found, Ok((Address::Tcp(to), _)) if to.port() == server.port));
    for addresses in [vec![closed.clone(), missing.clone()], vec![missing, closed]] {
        let failed = reach(addresses, by).await.err().unwrap();
        assert_eq!(failed.cause, ConnectCause::ClosedPort);
    }
}

#[tokio::test]
async fn a_socket_on_this_machine_is_a_host_too() {
    let folder = std::env::temp_dir().join(format!("tandem-socket-{}", std::process::id()));
    let mut to = config(5432, TlsMode::Off);
    to.host = folder.to_str().unwrap().into();
    assert_eq!(refusal(&to).await.cause, ConnectCause::UnknownHost);

    std::fs::create_dir(&folder).unwrap();
    let without = refusal(&to).await;
    // Nobody listens yet. A server that crashed leaves such a file behind.
    let socket = Socket::new(Domain::UNIX, Type::STREAM, None).unwrap();
    let file = SockAddr::unix(folder.join(".s.PGSQL.5432")).unwrap();
    socket.bind(&file).unwrap();
    let left_over = refusal(&to).await;
    socket.listen(1).unwrap();
    let silent = open_within(&to, SHORT).await.err().unwrap();
    to.tls = TlsMode::VerifyFull;
    let secure = refusal(&to).await;
    std::fs::remove_dir_all(&folder).unwrap();

    assert_eq!(without.cause, ConnectCause::ClosedPort);
    assert_eq!(
        silent.message,
        "The server did not finish the login within 1s."
    );
    assert_eq!(
        secure.message,
        "A local socket has no TLS. Switch TLS off for this source."
    );
    assert_eq!(left_over.cause, ConnectCause::ClosedPort);
}

#[tokio::test]
async fn a_source_that_is_not_filled_in_is_not_sent_anywhere() {
    let server = Server::start(async |mut client: Client| client.listen().await).await;
    let whole = config(server.port, TlsMode::Off);
    let without = [
        PostgresConfig {
            host: String::new(),
            ..whole.clone()
        },
        PostgresConfig {
            role: String::new(),
            ..whole.clone()
        },
        PostgresConfig {
            database: String::new(),
            ..whole.clone()
        },
        // The protocol ends every text with this.
        PostgresConfig {
            role: "a\0b".into(),
            ..whole.clone()
        },
        PostgresConfig {
            schema: Some("a\0b".into()),
            ..whole
        },
    ];
    let mut causes = Vec::new();
    for to in &without {
        causes.push(refusal(to).await.cause);
    }
    assert_eq!(causes[0], ConnectCause::UnknownHost);
    assert!(
        causes[1..]
            .iter()
            .all(|cause| *cause == ConnectCause::Other)
    );
    assert_eq!(server.outside.bytes(), b"");
}

/// Without a check of the certificate, TLS alone does not notice him. A login with SCRAM does.
#[tokio::test]
async fn somebody_in_the_middle_is_found_out_even_if_the_certificate_is_not_checked() {
    let real = DifficultServer::take().await;
    let login = real.login();
    let SourceConfig::Postgres(mut to) = login.config.clone() else {
        panic!("not PostgreSQL")
    };
    to.tls = TlsMode::Encrypt;
    let open =
        async |to: &PostgresConfig| open(to, login.password.as_ref(), &nowhere(), LIMIT).await;
    assert!(open(&to).await.is_ok());

    let behind = to.clone();
    let middle = Server::behind_tls(
        made().server("good", &TLS13),
        Vec::new(),
        move |mut client: Client| {
            let behind = behind.clone();
            async move {
                let (_, mut line) = Way::find(&behind, Deadline::after(LIMIT)).await.unwrap();
                client.pass_on(&mut line).await
            }
        },
    )
    .await;
    to.port = middle.port;
    let error = open(&to).await.err().unwrap();
    assert_eq!(error.cause, ConnectCause::Other);
    assert_eq!(error.code.as_deref(), Some("28000"));
    assert!(
        error.message.contains("Somebody in between"),
        "{}",
        error.message
    );
}

/// The same code says three things, depending on how far the login got.
#[tokio::test]
async fn a_refused_role_is_told_from_a_refused_address() {
    // A rule in `pg_hba.conf`.
    let by_rule = Server::start(async |mut client: Client| {
        client.listen_to_start().await?;
        client.say(&refuse("28000", b"no entry")).await?;
        client.listen().await
    })
    .await;
    let error = refusal_of(&by_rule, TlsMode::Off).await;
    assert_eq!(error.cause, ConnectCause::Other);
    assert_eq!(error.message, "no entry");

    // No password needed, but there is no such role.
    let without_role = Server::start(async |mut client: Client| {
        client.listen_to_start().await?;
        client.say(&request(0)).await?;
        client.say(&refuse("28000", b"no such role")).await?;
        client.listen().await
    })
    .await;
    let error = refusal_of(&without_role, TlsMode::Off).await;
    assert_eq!(error.cause, ConnectCause::WrongPassword);

    // Where nothing was bound to a certificate, nobody is accused of reading along.
    let md5 = message(b'R', b"\0\0\0\x05salt");
    let scram = message(b'R', b"\0\0\0\x0aSCRAM-SHA-256\0\0");
    for asked in [md5, scram] {
        let server = Server::start(move |mut client: Client| {
            let asked = asked.clone();
            async move {
                client.listen_to_start().await?;
                client.say(&asked).await?;
                client.listen_to_message().await?;
                client.say(&refuse("28000", b"no such role")).await?;
                client.listen().await
            }
        })
        .await;
        let error = refusal_of(&server, TlsMode::Off).await;
        assert_eq!(error.cause, ConnectCause::WrongPassword);
        assert_eq!(error.message, "no such role");
    }

    // What PostgreSQL says if it asks an LDAP server and that one says no.
    let made = made();
    let by_ldap = Server::behind_tls(
        made.server("good", &TLS13),
        Vec::new(),
        async |mut client: Client| {
            client.listen_to_start().await?;
            client.say(&request(3)).await?;
            client.listen_to_message().await?;
            client.say(&refuse("28000", b"LDAP says no")).await?;
            client.listen().await
        },
    )
    .await;
    let error = refusal_of(&by_ldap, TlsMode::VerifyFull).await;
    assert_eq!(error.cause, ConnectCause::WrongPassword);
}
