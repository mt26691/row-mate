//! The login itself, and what the server's answers mean.

use std::error::Error;
use std::io;
use std::sync::atomic::Ordering;

use tandem_connector_api::{ConnectCause, ConnectError, IgnoredFile, IgnoredWhy, PostgresConfig};
use tokio_postgres::Config;
use tokio_postgres::config::{SslMode, SslNegotiation};
use tokio_postgres::error::{DbError, SqlState};

use super::doorman::{Doorman, Stop};
use super::way::{Line, Ready, Way, broken, hung_up, not_postgres};
use super::{Deadline, failure, one_line, other};
use crate::session::PostgresSession;
use crate::sources::{FoundPassword, Places};

const READ_ONLY: &str = "default_transaction_read_only";

pub(super) async fn log_in(
    to: &PostgresConfig,
    password: FoundPassword,
    places: &Places,
    way: Way,
    mut line: Line,
    by: Deadline,
) -> Result<PostgresSession, ConnectError> {
    let tls = line.tls.take();
    let (doorman, asked) = Doorman::new(password.password.is_some(), way.carries_clear_text());
    line.doorman = Some(doorman);

    let logged_in = async {
        config(to, &password)
            .connect_raw(line, Ready)
            .await
            .map_err(|error| {
                let asked = asked.load(Ordering::Relaxed);
                explain(&error, asked, password.ignored.as_ref(), places)
            })
    };
    let (client, connection) = by
        .keep("The server did not finish the login", logged_in)
        .await?;

    // All settings went in one parameter, and of them every supported server reports this one. If it did not arrive,
    // neither did the schema, and statements would run somewhere else than the human thinks.
    if connection.parameter(READ_ONLY) != Some("on") {
        return Err(other(
            "The server did not take over the settings of the session, so it could write. A pooler between here and \
             the server may have dropped them. Connect to the server itself, or let the pooler pass on \
             `default_transaction_read_only` and `search_path`.",
        ));
    }
    Ok(PostgresSession::start(client, connection, way, tls))
}

fn config(to: &PostgresConfig, password: &FoundPassword) -> Config {
    let mut config = Config::new();
    config
        .user(&to.role)
        .dbname(&to.database)
        .application_name("Tandem")
        .options(settings(to.schema.as_deref()))
        // The line is ready, with or without TLS. This pair makes the driver take it as it is, see `Ready`.
        .ssl_mode(SslMode::Require)
        .ssl_negotiation(SslNegotiation::Direct);
    if let Some(password) = &password.password {
        config.password(password.expose());
    }
    config
}

/// The settings of a session, as the command line that a server takes at the start. They win over what `ALTER ROLE` and
/// `ALTER DATABASE` set, and `RESET` comes back to them.
fn settings(schema: Option<&str>) -> String {
    // Tandem only reads until it can ask the human about each write. Without `standard_conforming_strings` the server
    // would read a backslash in a text in another way than our own look at the statement.
    let mut settings = format!("-c {READ_ONLY}=on -c standard_conforming_strings=on");
    if let Some(schema) = schema.filter(|schema| !schema.is_empty()) {
        settings.push_str(" -c search_path=");
        for c in format!("\"{}\"", schema.replace('"', "\"\"")).chars() {
            // The server splits at white space that has no backslash before it.
            if c == '\\' || c.is_ascii_whitespace() || c == '\u{b}' {
                settings.push('\\');
            }
            settings.push(c);
        }
    }
    settings
}

/// `asked` says whether the server had begun with a login when it ended it.
fn explain(
    error: &tokio_postgres::Error,
    asked: bool,
    ignored: Option<&IgnoredFile>,
    places: &Places,
) -> ConnectError {
    if let Some(error) = error.as_db_error() {
        return refused(error, asked);
    }
    let broke = error
        .source()
        .and_then(|source| source.downcast_ref::<io::Error>());
    let stop = broke
        .and_then(io::Error::get_ref)
        .and_then(|source| source.downcast_ref::<Stop>());
    match (stop, broke) {
        (Some(Stop::NotPostgres), _) => not_postgres(),
        (Some(Stop::NoPassword), _) => no_password(ignored, places),
        (Some(Stop::ClearText), _) => other(
            "The server asks for the password in clear text. It was not sent, because this connection does not prove \
             who the server is. Choose a TLS mode that checks the certificate, or let the server ask with SCRAM.",
        ),
        (Some(Stop::Unsupported(kind)), _) => other(format!(
            "The server asks for a kind of login that Tandem does not support (number {kind}), such as Kerberos."
        )),
        (None, Some(broke)) => broken(broke),
        (None, None) if error.is_closed() => hung_up(),
        // What the driver says itself. It repeats neither the password nor the role.
        (None, None) => other(format!("The login failed: {error}.")),
    }
}

fn no_password(ignored: Option<&IgnoredFile>, places: &Places) -> ConnectError {
    let mut message = String::from("The server asks for a password, and there is none.");
    if let Some(ignored) = ignored {
        let file = places.short(&ignored.path);
        message.push_str(&match ignored.why {
            IgnoredWhy::OthersCanRead => format!(
                " {file} was not used, because other users of this computer have access to it. `chmod 600 {file}` \
                 changes that."
            ),
            IgnoredWhy::NotReadable => format!(" {file} was not used, because it can not be read."),
        });
    }
    failure(ConnectCause::WrongPassword, message)
}

/// Only codes decide, and how far the login got. The text is in the language of the server.
fn refused(error: &DbError, asked: bool) -> ConnectError {
    let code = error.code();
    let cause = if *code == SqlState::INVALID_PASSWORD {
        ConnectCause::WrongPassword
    } else if *code == SqlState::INVALID_AUTHORIZATION_SPECIFICATION && asked {
        // The role does not exist or may not log in. Without having begun a login, it is a rule about the address, the
        // role and the encryption together, and then a new password does not help.
        ConnectCause::WrongPassword
    } else if *code == SqlState::INVALID_CATALOG_NAME {
        ConnectCause::UnknownDatabase
    } else if *code == SqlState::TOO_MANY_CONNECTIONS {
        ConnectCause::NoFreeSlot
    } else {
        ConnectCause::Other
    };
    let mut message = said(error);
    if *code == SqlState::PROTOCOL_VIOLATION {
        message.push_str(
            "\nA pooler such as PgBouncer says this when it does not know the settings of a session. Connect to the \
             server itself, or let the pooler pass on `default_transaction_read_only` and `search_path`.",
        );
    }
    ConnectError {
        cause,
        code: Some(one_line(code.code())),
        message,
    }
}

/// Everything that the server said, one sentence per line.
pub(super) fn said(error: &DbError) -> String {
    let parts = [Some(error.message()), error.detail(), error.hint()];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    parts.join("\n")
}
