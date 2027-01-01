//! From a source to a session that is logged in, or to the reason why there is none.
//!
//! Testing a source and connecting to it both come through [`open`], so they cannot disagree. What it promises:
//!
//! - **TLS is never weaker than the source says.** Nothing falls back to plain text. Role, database and password leave
//!   the machine only after TLS stands and the certificate passed.
//! - **A password goes in clear text only through TLS that was checked.** Passwords that the server lets us prove, as
//!   with SCRAM, go everywhere.
//! - **The settings of a session hold from its first statement on.** They travel with the start of the connection. The
//!   server confirms them, because a pooler can drop them without a word.
//! - **Every step ends**, see [`LIMIT`]. Dropping the future closes the connection.
//! - **Causes come from codes and from how far the connection got**, never from the text of a message. Servers
//!   translate those.

mod doorman;
mod listener;
mod login;
mod report;
#[cfg(test)]
mod tests;
mod tls;
mod way;

use std::time::Duration;

use tandem_connector_api::{ConnectCause, ConnectError, PostgresConfig, Secret};
use tokio::time::{Instant, timeout_at};

pub(crate) use listener::Heard;
pub(crate) use report::look_around;
pub(crate) use way::{Line, Ready, Way};

use crate::session::PostgresSession;
use crate::sources::{FoundPassword, Places, look_up_password};

/// How long connecting may take, from the name of the host to the end of the login.
///
/// A resolver that gets no answer usually tries twice for 5 s. A name that does not exist should still be called
/// unknown then, and not late.
pub(crate) const LIMIT: Duration = Duration::from_secs(15);

/// Opens one session. Without a password, `.pgpass` is asked as `psql` would.
pub(crate) async fn open(
    to: &PostgresConfig,
    password: Option<&Secret>,
    places: &Places,
    limit: Duration,
) -> Result<PostgresSession, ConnectError> {
    let by = Deadline::after(limit);
    if to.role.is_empty() {
        return Err(other("The source names no role."));
    }
    // The server would take the one that is called like the role, and nobody asked for that.
    if to.database.is_empty() {
        return Err(other("The source names no database."));
    }
    // No server accepts an empty password, so an empty field means that we hold none.
    let password = match password.filter(|password| !password.expose().is_empty()) {
        Some(password) => FoundPassword {
            password: Some(password.clone()),
            ignored: None,
        },
        None => {
            let looked_up = async { Ok(look_up_password(to, places.clone()).await) };
            by.keep("The password file could not be read", looked_up)
                .await?
        }
    };
    let (way, line) = Way::find(to, by).await?;
    login::log_in(to, password, places, way, line, by).await
}

/// When we give up. One for all steps, so that they cannot add up to something nobody waits for.
#[derive(Clone, Copy)]
pub(crate) struct Deadline {
    at: Instant,
    limit: Duration,
}

impl Deadline {
    pub fn after(limit: Duration) -> Self {
        Self {
            at: Instant::now() + limit,
            limit,
        }
    }

    fn left(self) -> Duration {
        self.at.saturating_duration_since(Instant::now())
    }

    /// Ends the step when the time is up. `late` is the beginning of the sentence that then says so.
    pub async fn keep<T>(
        self,
        late: &str,
        step: impl Future<Output = Result<T, ConnectError>>,
    ) -> Result<T, ConnectError> {
        timeout_at(self.at, step)
            .await
            .unwrap_or_else(|_| Err(other(format!("{late} within {:?}.", self.limit))))
    }
}

fn failure(cause: ConnectCause, message: impl Into<String>) -> ConnectError {
    ConnectError {
        cause,
        code: None,
        message: message.into(),
    }
}

fn other(message: impl Into<String>) -> ConnectError {
    failure(ConnectCause::Other, message)
}

/// Cleans a short text that somebody else chose before it stands inside one of our sentences.
fn one_line(text: &str) -> String {
    const LONGEST: usize = 100;
    text.chars()
        .filter(|c| !c.is_control())
        .take(LONGEST)
        .collect()
}
