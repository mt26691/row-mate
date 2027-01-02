//! The server's own tree of a statement: how it is fetched, and how it is read. What it means is judged elsewhere.
//!
//! PostgreSQL can print what it makes of a text: names resolved, operators chosen, views and policies expanded. It does
//! so when it prepares a statement, before anything of it is planned or run (ADR 3). [`fetch`] asks for that, and
//! [`read`] turns the text into nodes. Both say [`Doubt`] when something is not exactly as we know it.
//!
//! What protects the way from the text to the tree:
//!
//! 1. Nothing goes out unless the server has confirmed a transaction. Whoever calls has opened it.
//! 2. What decides how a text is read is set directly before the text, see "How a text is read" in `facts/postgres.md`.
//!    **This counts for this one reading.** Whoever sends the text again sets it again, because a function that ran here
//!    can have changed it.
//! 3. While the server looks at a text, the check of a domain can run, and so the code of anybody. It can print trees,
//!    raise a notice that looks like one, switch the printing off, and change how a tree is written. So only what the
//!    server printed for the statement itself counts, there has to be exactly one such tree, and what decides how it is
//!    written has to be as we set it. All such code runs before the server prints the tree, so nothing can set it back
//!    unseen.
//! 4. No savepoint surrounds it. Going back to one would give away the locks that the look took, and with them the
//!    promise that what was judged is what runs.
//!
//! Every setting is for this transaction only. They are set back right away all the same, because other statements
//! follow, and their trees belong neither to us nor into the server's log.
//!
//! The tree holds every literal and every name of the statement. So nothing here prints it, and no error has a part of
//! it.

mod nodes;
mod notices;
mod reader;
#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::fmt;
use std::pin::pin;
use std::time::Duration;

use tokio::{join, select};
use tokio_postgres::error::{DbError, Severity};
use tokio_postgres::{Error, SimpleQueryMessage};

use crate::session::PostgresSession;
pub(crate) use nodes::{Kind, Label, Role};
pub(crate) use notices::Notices;
pub(crate) use reader::{NOTHING, Node, Value, read, read_expression};

/// As much as our own parser reads.
const LONGEST: usize = 1 << 20;

/// Goes directly before the text, and nothing in it runs code of anybody else.
///
/// The server's own log would get the tree too. Only some roles may prevent that, and for the others an error would end
/// the transaction, so it is asked first. The printing comes last, or our own statements would be printed as well.
const SWITCH_ON: &str = "\
SELECT pg_catalog.current_setting('debug_print_rewritten'),
       pg_catalog.current_setting('debug_pretty_print'),
       pg_catalog.current_setting('client_min_messages'),
       pg_catalog.current_setting('log_min_messages');
SET LOCAL debug_print_rewritten = off;
SELECT CASE WHEN pg_catalog.has_parameter_privilege('log_min_messages', 'SET')
            THEN pg_catalog.set_config('log_min_messages', 'fatal', true) END;
SET LOCAL debug_pretty_print = off;
SET LOCAL client_min_messages = log;
SET LOCAL client_encoding = 'UTF8';
SET LOCAL standard_conforming_strings = on;
SET LOCAL debug_print_rewritten = on";

/// How long an agent waits for the rest of a tree that is too long anyway. About what a new session costs, so that it
/// never waits for much more than twice the shorter of the two.
const WORTH: Duration = Duration::from_secs(1);

/// How many statements of [`SWITCH_ON`] the server prints itself, if the session had the printing on before.
const PRINTED_BEFORE: usize = 2;

/// Who the session belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whose {
    /// It has nothing that a new one would not have.
    Agent,
    /// It can have temporary tables, settings and an open transaction. Nobody ends it but the human.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T315 is the first to look at what a human ran")
    )]
    Human,
}

/// The tree of one statement, as text.
pub(crate) struct Tree {
    /// For [`read`].
    pub text: String,
    /// The real type of each column of the result. A domain counts as what it is made of.
    pub types: Vec<u32>,
}

impl fmt::Debug for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a tree of {} bytes", self.text.len())
    }
}

/// Why nobody can say what a statement does. It names nothing of the statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doubt {
    /// The text, or its tree. That one was thrown away while it arrived, so the session goes on.
    TooLong,
    /// In the text.
    ZeroByte,
    /// The server printed nothing. Some do not allow it, an empty text has none, and a function can switch it off.
    NoTree,
    /// There are more than the one of the statement.
    SeveralTrees,
    /// A function that ran meanwhile has changed how a tree is written.
    Changed,
    /// The server may have cut through a name, so that its rest can pass for anything.
    Cut,
    TooDeep,
    UnknownNode,
    /// Also one that is there twice.
    UnknownLabel,
    /// Something is missing, or is where nothing belongs.
    Shape,
    /// Following every value would take too long.
    TooMuch,
}

pub(crate) enum NoTree {
    /// Nobody may take the statement for a read. The transaction goes on.
    NotKnown(Doubt),
    /// The server did not accept the text, or something ended the look, such as a cancel. The transaction is over, and
    /// only a `ROLLBACK` helps. The message can quote a literal of the statement, or whatever a function raised.
    Refused(Box<DbError>),
    /// The tree was so long that we hung up, which happens only to an agent. Nobody may take the statement for a read,
    /// and the session is gone.
    HungUp,
    /// No transaction is open, so nothing was sent.
    NoTransaction,
    /// The connection is gone, or in a state that nobody knows.
    Lost,
}

impl fmt::Debug for NoTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotKnown(doubt) => write!(f, "NotKnown({doubt:?})"),
            Self::Refused(said) => write!(f, "Refused({})", said.code().code()),
            Self::HungUp => f.write_str("HungUp"),
            Self::NoTransaction => f.write_str("NoTransaction"),
            Self::Lost => f.write_str("Lost"),
        }
    }
}

impl From<Doubt> for NoTree {
    fn from(doubt: Doubt) -> Self {
        Self::NotKnown(doubt)
    }
}

impl From<Error> for NoTree {
    fn from(error: Error) -> Self {
        match error.as_db_error() {
            // The server hangs up after the other two.
            Some(said)
                if !matches!(
                    said.parsed_severity(),
                    Some(Severity::Fatal | Severity::Panic)
                ) =>
            {
                Self::Refused(Box::new(said.clone()))
            }
            _ => Self::Lost,
        }
    }
}

/// Lets the server look at a statement and print its tree. Takes two round trips.
///
/// A transaction has to be open, and every answer before this one has been read to its end. The driver passes on an
/// error earlier than that, so after one, roll back first. The locks that the look takes stay until the transaction
/// ends, and as long as it lasts, nothing that the tree names can change.
///
/// The look can take any time, for example while somebody else holds a lock. Cancel the session to end it, which works
/// inside of a `turn`. Whoever drops the future instead has to roll back before anything else, because then the settings
/// are still changed.
///
/// A cancel does not help while the server writes a tree: it ends only when all of it is sent, and so do the server's own
/// limits. Three kilobytes of text can have a tree of a hundred million bytes. Our side throws it away, see
/// `connect/listener.rs`, but it still has to come over the network. So with an agent we hang up.
pub(crate) async fn fetch(
    session: &PostgresSession,
    text: &str,
    whose: Whose,
) -> Result<Tree, NoTree> {
    if text.len() > LONGEST {
        return Err(Doubt::TooLong.into());
    }
    // The protocol ends a text at the first zero byte, and the server would judge only a part of it.
    if text.contains('\0') {
        return Err(Doubt::ZeroByte.into());
    }
    if !session.heard.is_in_transaction() {
        return Err(NoTree::NoTransaction);
    }
    let client = &session.client;
    let listening = session.notices.listen();
    session.heard.take_left_out();
    let mut look = pin!(async {
        join!(
            // They are sent in this order.
            biased;
            client.simple_query(SWITCH_ON),
            client.prepare(text),
        )
    });
    let (before, prepared) = select! {
        biased;
        answers = &mut look => answers,
        () = session.heard.leaves_out_for(WORTH), if whose == Whose::Agent => {
            session.hang_up();
            // Ends as soon as the connection is closed.
            let _ = look.await;
            return Err(NoTree::HungUp);
        }
    };
    let printed = listening.end();
    let before = Before::of(&before?).ok_or(NoTree::Lost)?;
    let has_columns = match prepared {
        // Before the next request, because behind a pooler only this server knows its name.
        Ok(prepared) => {
            drop(prepared);
            true
        }
        // The name of a column is no UTF-8, because a function has changed the encoding. What comes next shows whether
        // the connection still works.
        Err(error) if error.as_db_error().is_none() && !error.is_closed() => false,
        Err(error) => return Err(error.into()),
    };
    let types = session.heard.take_types();
    let after = client.simple_query(&before.switch_back()).await?;
    if !session.heard.is_in_transaction() {
        return Err(NoTree::Lost);
    }
    if !has_columns || !values(&after).starts_with(&[Some("off"), Some("UTF8")]) {
        return Err(Doubt::Changed.into());
    }
    match before.only(printed) {
        Ok(text) => Ok(Tree { text, types }),
        Err(Doubt::NoTree) if session.heard.take_left_out() => Err(Doubt::TooLong.into()),
        Err(doubt) => Err(doubt.into()),
    }
}

/// What the session had set.
struct Before {
    printing: String,
    pretty: String,
    to_us: String,
    /// `None` if the role may not change what the server writes into its log.
    to_log: Option<String>,
}

impl Before {
    fn of(answer: &[SimpleQueryMessage]) -> Option<Self> {
        let [printing, pretty, to_us, to_log, lowered] = values(answer)[..] else {
            return None;
        };
        Some(Self {
            printing: printing?.to_owned(),
            pretty: pretty?.to_owned(),
            to_us: to_us?.to_owned(),
            to_log: lowered.and(to_log).map(ToOwned::to_owned),
        })
    }

    /// First it asks how the tree was written. How a text is read stays as we set it, because until the transaction
    /// ends, every other value would be a danger.
    fn switch_back(&self) -> String {
        let all = [
            ("debug_pretty_print", Some(&self.pretty)),
            ("client_min_messages", Some(&self.to_us)),
            ("log_min_messages", self.to_log.as_ref()),
            ("debug_print_rewritten", Some(&self.printing)),
        ];
        let back = all.into_iter().filter_map(|(name, value)| {
            let value = value?.replace('\\', r"\\").replace('\'', "''");
            Some(format!(
                ", pg_catalog.set_config('{name}', E'{value}', true)"
            ))
        });
        let back: String = back.collect();
        format!(
            "SET LOCAL debug_print_rewritten = off;
SELECT pg_catalog.current_setting('debug_pretty_print'), pg_catalog.current_setting('client_encoding'){back};
SET LOCAL client_encoding = 'UTF8';
SET LOCAL standard_conforming_strings = on"
        )
    }

    /// The tree of the statement, out of everything that the server printed for the requests of this session.
    fn only(&self, mut printed: Vec<String>) -> Result<String, Doubt> {
        let is_heard = self.to_us == "log" || self.to_us.starts_with("debug");
        let ours = if self.printing == "on" && is_heard {
            PRINTED_BEFORE
        } else {
            0
        };
        match printed.len().cmp(&(ours + 1)) {
            Ordering::Less => Err(Doubt::NoTree),
            Ordering::Greater => Err(Doubt::SeveralTrees),
            Ordering::Equal => printed.pop().ok_or(Doubt::NoTree),
        }
    }
}

/// All values of an answer, one after the other.
fn values(answer: &[SimpleQueryMessage]) -> Vec<Option<&str>> {
    let rows = answer.iter().filter_map(|message| match message {
        SimpleQueryMessage::Row(row) => Some(row),
        _ => None,
    });
    rows.flat_map(|row| (0..row.len()).map(|at| row.get(at)))
        .collect()
}
