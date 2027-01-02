use std::fmt;
use std::time::Duration;

use thiserror::Error;

use crate::CloudRefusal;

/// Why there is no connection. `Debug` and `Display` leave out the message, because servers repeat names in it.
#[derive(Clone, PartialEq, Eq, Error)]
#[error("no connection: {cause:?}")]
pub struct ConnectError {
    pub cause: ConnectCause,
    /// The server's own code, such as `53300`, if it got that far.
    pub code: Option<String>,
    /// What the server or the system said. For the human's eyes.
    pub message: String,
}

impl fmt::Debug for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectError")
            .field("cause", &self.cause)
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

/// In the order in which a connection passes them, so each one says that the earlier ones were fine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectCause {
    /// Google did not let us get as far as a server, or the source is Google's own.
    Cloud(CloudRefusal),
    UnknownHost,
    /// Nobody said a word at this address for as long as we waited. Not for a server that answers slowly.
    NoAnswer,
    ClosedPort,
    /// Nobody that we trust vouches for it. The right certificate file in the source helps. The password was not sent.
    UntrustedCertificate,
    /// For another host, out of date, or not the server's own. No certificate file helps. The password was not sent.
    BadCertificate,
    /// Or an unknown role: servers do not say which of the two. The human is then asked for another one, so a source
    /// without a password never ends like this.
    WrongPassword,
    UnknownDatabase,
    NoFreeSlot,
    /// None of these, such as a server that began to answer and did not get done in time. Only the message tells.
    Other,
}

/// What the server answered instead of a result. `Debug` and `Display` show the code only: messages can hold whole rows.
#[derive(Clone, PartialEq, Eq, Error)]
#[error("database error {code}")]
pub struct DatabaseError {
    /// The SQLSTATE.
    pub code: String,
    pub message: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
    /// A byte in the text of the statement as the connector got it, whatever the connector made of it for the server.
    pub position: Option<usize>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub column: Option<String>,
    pub constraint: Option<String>,
    pub cause: Option<DatabaseCause>,
    /// `false` only if the server refused the statement before anything ran. Then its message holds no row value.
    pub ran: bool,
}

impl fmt::Debug for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseError")
            .field("code", &self.code)
            .field("position", &self.position)
            .field("cause", &self.cause)
            .field("ran", &self.ran)
            .finish_non_exhaustive()
    }
}

/// The common causes for which the app has a plain sentence of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseCause {
    /// We asked for it. What somebody else has ended has another cause or none, whatever code the server gives it.
    Cancelled,
    /// A replica had to apply a change from its primary.
    StoppedByReplica,
    /// The server's own time limit, and how long that is if we know.
    TimeLimit {
        after: Option<Duration>,
    },
    NoFreeConnection,
    MissingPrivilege,
    /// An earlier error ended the transaction, and only a rollback helps.
    AbortedTransaction,
    /// The server knows no table, column, function, type or schema of a name in the statement. What we remember of the
    /// catalog may be old then, so it is read again once.
    DoesNotExist,
}

/// Why a run failed.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RunError {
    /// Nothing was sent.
    #[error(transparent)]
    Connect(#[from] ConnectError),
    #[error("the connection was lost")]
    ConnectionLost,
    #[error(transparent)]
    Database(Box<DatabaseError>),
    #[error("not sent: {0:?}")]
    Refused(Refusal),
    /// A fault of our own. The connector panicked.
    #[error("the connector broke")]
    Broken,
}

impl From<DatabaseError> for RunError {
    fn from(error: DatabaseError) -> Self {
        Self::Database(Box::new(error))
    }
}

/// Why we did not send a statement at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// There is none where the sender pointed.
    NoStatement,
    /// One run is one statement.
    SeveralStatements,
    /// This version only reads.
    OnlyReads,
}
