//! The login itself, and what the server's answers mean.

use std::error::Error;
use std::io;
use std::sync::Arc;

use tandem_connector_api::{ConnectCause, ConnectError, IgnoredFile, IgnoredWhy, PostgresConfig};
use tokio_postgres::Config;
use tokio_postgres::config::{SslMode, SslNegotiation};
use tokio_postgres::error::{DbError, SqlState};

use super::doorman::{Doorman, NOT_ASKED, Progress, SASL, SASL_CONTINUE, Stop};
use super::listener::{Heard, Listener};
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
    let progress = Progress::new();
    let heard = Arc::new(Heard::default());
    let doorman = Doorman::new(
        password.password.is_some(),
        way.carries_clear_text(),
        progress.clone(),
    );
    line.watched = Some((doorman, Listener::new(heard.clone())));

    let is_encrypted = tls.is_some();
    let logged_in = async {
        config(to, &password)
            .connect_raw(line, Ready)
            .await
            .map_err(|error| {
                let reached = (progress.request(), is_encrypted);
                explain(&error, reached, password.ignored.as_ref(), places)
            })
    };
    let (client, connection) = by
        .keep("The server did not finish the login", logged_in)
        .await?;

    check_settings(to, |name| connection.parameter(name))?;
    Ok(PostgresSession::start(client, connection, way, tls, heard))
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

/// A pooler can drop the settings without a word, or only say that it took them. Then the session could write, or
/// statements would run in another schema than the human thinks.
fn check_settings<'a>(
    to: &PostgresConfig,
    reported: impl Fn(&str) -> Option<&'a str>,
) -> Result<(), ConnectError> {
    // They all travel in one parameter, and every server from 14 on reports this one. If it arrived, so did the others.
    if reported(READ_ONLY) != Some("on") {
        return Err(other(
            "The server did not take over the settings of the session, so it could write. A pooler between here and \
             the server may have dropped them. Connect to the server itself, or let the pooler pass on \
             `default_transaction_read_only` and `search_path`.",
        ));
    }
    // Servers report the search path only from 18 on. If one before says it, PgBouncer made that up: it can only set
    // what the server itself reports, so the schema went nowhere.
    let version = reported("server_version").and_then(|version| {
        let digits = version.split(|c: char| !c.is_ascii_digit()).next()?;
        digits.parse::<u32>().ok()
    });
    let has_schema = to.schema.as_ref().is_some_and(|schema| !schema.is_empty());
    if has_schema && reported("search_path").is_some() && version.is_none_or(|version| version < 18)
    {
        return Err(other(
            "The pooler between here and the server cannot pass on the schema to a PostgreSQL before 18. Connect to \
             the server itself, or leave the schema of the source empty.",
        ));
    }
    Ok(())
}

/// What the server asked for last, and whether that was inside TLS.
type Reached = (u32, bool);

fn explain(
    error: &tokio_postgres::Error,
    reached: Reached,
    ignored: Option<&IgnoredFile>,
    places: &Places,
) -> ConnectError {
    if let Some(error) = error.as_db_error() {
        return refused(error, reached);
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
            IgnoredWhy::NotReadable => format!(" {file} was not used, because it cannot be read."),
        });
    }
    failure(ConnectCause::WrongPassword, message)
}

/// Only codes decide, and how far the login got. The text is in the language of the server.
fn refused(error: &DbError, reached: Reached) -> ConnectError {
    let mut message = said(error);
    let code = error.code();
    let cause = if *code == SqlState::INVALID_PASSWORD {
        ConnectCause::WrongPassword
    } else if *code == SqlState::INVALID_AUTHORIZATION_SPECIFICATION {
        match reached {
            // A rule about the address, the role and the encryption together. Another password does not help.
            (NOT_ASKED, _) => ConnectCause::Other,
            // SCRAM has its own code for a wrong password. This is about the certificate that the login was bound to.
            (SASL | SASL_CONTINUE, true) => {
                message.push_str(
                    "\nThe server has another certificate than the one that arrived here. Somebody in between may be \
                     reading along. Your password was not sent.",
                );
                ConnectCause::Other
            }
            // The role does not exist or may not log in, or LDAP and the like did not take the password.
            _ => ConnectCause::WrongPassword,
        }
    } else if *code == SqlState::INVALID_CATALOG_NAME {
        ConnectCause::UnknownDatabase
    } else if *code == SqlState::TOO_MANY_CONNECTIONS {
        ConnectCause::NoFreeSlot
    } else {
        ConnectCause::Other
    };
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
