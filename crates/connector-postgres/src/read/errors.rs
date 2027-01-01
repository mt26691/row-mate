//! What went wrong, by codes and by what we did ourselves. Servers translate their messages, so no text decides.

use std::error::Error as _;
use std::io;
use std::str::Utf8Error;
use std::time::Duration;

use tandem_connector_api::{DatabaseCause, DatabaseError, RunError};
use tokio_postgres::Error;
use tokio_postgres::error::{DbError, ErrorPosition, Severity, SqlState};

/// Why an answer ended early.
pub(super) enum Fault {
    /// The server refused the statement of the human, and the connection still works.
    Said(Box<DbError>),
    /// The same for something that we sent around it. A position in that is nothing to show.
    SaidToUs(Box<DbError>),
    /// Something is no UTF-8, so the server writes another encoding.
    Unreadable,
    /// The connection is gone, or in a state that nobody knows.
    Lost,
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        match error.as_db_error() {
            // The server hangs up after such an error: an administrator or one of its own limits ended the session.
            Some(said)
                if matches!(
                    said.parsed_severity(),
                    Some(Severity::Fatal | Severity::Panic)
                ) =>
            {
                tracing::warn!(code = said.code().code(), "the server ended the session");
                Self::Lost
            }
            Some(said) => Self::Said(Box::new(said.clone())),
            None if is_no_utf8(&error) => Self::Unreadable,
            None => Self::Lost,
        }
    }
}

/// Only then the next message can still be trusted. The driver has no kind for it that we could ask for.
fn is_no_utf8(error: &Error) -> bool {
    error.source().is_some_and(|cause| {
        let inner = cause
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref);
        match inner {
            Some(inner) => inner.is::<Utf8Error>(),
            None => cause.is::<Utf8Error>(),
        }
    })
}

/// What the app has a sentence of its own for. `over` is the limit of the server for one statement, if so much time
/// has passed.
pub(super) fn cause(
    code: &SqlState,
    was_cancelled: bool,
    over: Option<Duration>,
    is_replica: bool,
) -> Option<DatabaseCause> {
    match *code {
        // The limit of the server has the same code as a cancel. If it was neither, somebody else cancelled it, and
        // then the server's text says all there is.
        SqlState::QUERY_CANCELED if was_cancelled => None,
        SqlState::QUERY_CANCELED => {
            over.map(|limit| DatabaseCause::TimeLimit { after: Some(limit) })
        }
        // Two writers in each other's way have this code too, but not on a replica, where nobody writes.
        SqlState::T_R_SERIALIZATION_FAILURE if is_replica => Some(DatabaseCause::StoppedByReplica),
        SqlState::TOO_MANY_CONNECTIONS => Some(DatabaseCause::NoFreeConnection),
        SqlState::INSUFFICIENT_PRIVILEGE => Some(DatabaseCause::MissingPrivilege),
        SqlState::IN_FAILED_SQL_TRANSACTION => Some(DatabaseCause::AbortedTransaction),
        _ => None,
    }
}

/// `text` is what the position counts in.
pub(super) fn database_error(
    said: &DbError,
    text: Option<&str>,
    cause: Option<DatabaseCause>,
    ran: bool,
) -> DatabaseError {
    let own = |text: Option<&str>| text.map(ToOwned::to_owned);
    DatabaseError {
        code: said.code().code().to_owned(),
        message: said.message().to_owned(),
        detail: own(said.detail()),
        hint: own(said.hint()),
        position: match said.position() {
            Some(ErrorPosition::Original(at)) => text.and_then(|text| byte_of(text, *at)),
            // In a text that a function runs, and the human does not see.
            Some(ErrorPosition::Internal { .. }) | None => None,
        },
        schema: own(said.schema()),
        table: own(said.table()),
        column: own(said.column()),
        constraint: own(said.constraint()),
        cause,
        // Already while it looks at a statement, the server can run the check of a domain. Such a function leaves its
        // trace here, and its message can hold anything.
        ran: ran || said.where_().is_some(),
    }
}

/// Of something that was only prepared: the human already gave this name to a statement.
pub(super) fn is_name_taken(error: &RunError) -> bool {
    matches!(error, RunError::Database(said) if said.code == SqlState::DUPLICATE_PSTATEMENT.code())
}

/// The server counts characters from 1. Behind the last one is a place too, where something is missing.
fn byte_of(text: &str, character: u32) -> Option<usize> {
    let at = usize::try_from(character).ok()?.checked_sub(1)?;
    let mut starts = text.char_indices().map(|(byte, _)| byte);
    starts.nth(at).or_else(|| {
        let length = text.chars().count();
        (at == length).then_some(text.len())
    })
}

/// A cancel that came before the statement was sent, in the words of the server.
pub(super) fn cancelled_early() -> DatabaseError {
    ours(
        SqlState::QUERY_CANCELED,
        "canceling statement due to user request",
        None,
    )
}

/// The protocol ends a text at the first zero byte, so the server would see only a part of it. This is what it says
/// where it meets one.
pub(super) fn zero_byte(at: usize) -> DatabaseError {
    ours(
        SqlState::CHARACTER_NOT_IN_REPERTOIRE,
        "invalid byte sequence for encoding \"UTF8\": 0x00",
        Some(at),
    )
}

/// Something that arrived looks like something else, or could not be read at all.
pub(super) fn another_encoding() -> DatabaseError {
    DatabaseError {
        hint: Some("A function that the statement calls sets client_encoding.".to_owned()),
        ran: true,
        ..ours(
            SqlState::CHARACTER_NOT_IN_REPERTOIRE,
            "client_encoding was changed while the statement ran, so what came back cannot be trusted",
            None,
        )
    }
}

fn ours(code: SqlState, message: &str, position: Option<usize>) -> DatabaseError {
    DatabaseError {
        code: code.code().to_owned(),
        message: message.to_owned(),
        detail: None,
        hint: None,
        position,
        schema: None,
        table: None,
        column: None,
        constraint: None,
        cause: None,
        ran: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_points_to_the_same_character() {
        let text = "SELECT 'ế🗓', tên";
        let name = text.find("tên").unwrap();
        assert_eq!(byte_of(text, 1), Some(0));
        assert_eq!(byte_of(text, 14), Some(name));
        assert_eq!(byte_of(text, 16), Some(text.len() - 1));
        assert_eq!(byte_of(text, 17), Some(text.len()));
        assert_eq!(byte_of(text, 18), None);
        assert_eq!(byte_of(text, 0), None);
        assert_eq!(byte_of("", 1), Some(0));
    }
}
